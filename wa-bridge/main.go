// magnup-wa-bridge: one person's WhatsApp account for magnup-omni (docs/KOPRULER.md).
//
// Commands come on standard input and events go to standard output, one JSON object a line
// (crates/magnup-omni/src/bridge_whatsapp.rs is the other side). It is a program of its own
// because the protocol's library (whatsmeow, MPL-2.0) is written in Go. It listens on nothing,
// logs nothing, and its only file is --db: the keys of this linked device.
package main

import (
	"bufio"
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"os"
	"strings"
	"sync"
	"time"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/proto/waCompanionReg"
	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/proto/waHistorySync"
	"go.mau.fi/whatsmeow/store"
	"go.mau.fi/whatsmeow/store/sqlstore"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	waLog "go.mau.fi/whatsmeow/util/log"
	"google.golang.org/protobuf/proto"
	_ "modernc.org/sqlite"
)

const perRoom = 30

type command struct {
	Cmd     string `json:"cmd"`
	Message int64  `json:"message"`
	Room    string `json:"room"`
	Text    string `json:"text"`
	ID      string `json:"id"`
}

type message struct {
	Room     string `json:"room"`
	RoomName string `json:"room_name,omitempty"`
	Kind     string `json:"kind,omitempty"`
	ID       string `json:"id"`
	Author   string `json:"author,omitempty"`
	Mine     bool   `json:"mine,omitempty"`
	Text     string `json:"text,omitempty"`
	At       int64  `json:"at,omitempty"`
	Op       string `json:"op,omitempty"`
	Old      bool   `json:"old,omitempty"`
}

type room struct {
	ID   string `json:"id"`
	Name string `json:"name,omitempty"`
	Kind string `json:"kind"`
}

type bridge struct {
	ctx  context.Context
	cli  *whatsmeow.Client
	days int
	out  sync.Mutex
	enc  *json.Encoder
	done chan int

	mu sync.Mutex
	// The last message of each chat that somebody else wrote: what "read" is about.
	last   map[string]lastMessage
	groups map[string]string
}

type lastMessage struct {
	id     types.MessageID
	chat   types.JID
	sender types.JID
	at     time.Time
}

func (b *bridge) say(v map[string]any) {
	b.out.Lock()
	defer b.out.Unlock()
	_ = b.enc.Encode(v)
}

// end says why this stops, and stops.
func (b *bridge) end(ev, why string) {
	b.say(map[string]any{"ev": ev, "error": why})
	select {
	case b.done <- 0:
	default:
	}
}

func main() {
	db := flag.String("db", "", "this account's keys")
	days := flag.Int("history-days", 7, "how old a message may be when an account is linked")
	version := flag.Bool("version", false, "")
	flag.Parse()
	if *version {
		fmt.Println("magnup-wa-bridge", buildVersion)
		return
	}
	if *db == "" {
		fmt.Fprintln(os.Stderr, "--db is needed (magnup-omni starts this program)")
		os.Exit(2)
	}
	os.Exit(run(*db, *days))
}

// buildVersion is set by the build (-ldflags -X).
var buildVersion = "dev"

func run(path string, days int) int {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	b := &bridge{ctx: ctx, days: days, enc: json.NewEncoder(os.Stdout), done: make(chan int, 1), last: map[string]lastMessage{}, groups: map[string]string{}}
	b.enc.SetEscapeHTML(false)
	container, err := open(ctx, path)
	if err != nil {
		b.say(map[string]any{"ev": "off", "error": "WhatsApp: " + err.Error()})
		return 1
	}
	defer container.Close()
	device, err := container.GetFirstDevice(ctx)
	if err != nil {
		b.say(map[string]any{"ev": "off", "error": "WhatsApp: " + err.Error()})
		return 1
	}
	b.use(device)
	defer b.cli.Disconnect()

	lines := make(chan command)
	go func() {
		defer close(lines)
		in := bufio.NewScanner(os.Stdin)
		in.Buffer(make([]byte, 64*1024), 4*1024*1024)
		for in.Scan() {
			var c command
			if json.Unmarshal(in.Bytes(), &c) == nil {
				lines <- c
			}
		}
	}()
	for {
		select {
		case code := <-b.done:
			return code
		case c, ok := <-lines:
			if !ok {
				// magnup-omni is gone.
				return 0
			}
			b.do(c)
		}
	}
}

func open(ctx context.Context, path string) (*sqlstore.Container, error) {
	// Made before the library does, so that nobody else can read it.
	f, err := os.OpenFile(path, os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		return nil, err
	}
	f.Close()
	db, err := sql.Open("sqlite", "file:"+path+"?_txlock=immediate&_pragma=busy_timeout(10000)&_pragma=foreign_keys(1)&_pragma=journal_mode(WAL)&_pragma=synchronous(NORMAL)")
	if err != nil {
		return nil, err
	}
	c := sqlstore.NewWithDB(db, "sqlite3", waLog.Noop)
	if err := c.Upgrade(ctx); err != nil {
		db.Close()
		return nil, err
	}
	return c, nil
}

func (b *bridge) use(device *store.Device) {
	// What the person sees in "Linked devices" on their phone.
	store.DeviceProps.Os = proto.String("Magnup")
	store.DeviceProps.PlatformType = waCompanionReg.DeviceProps_DESKTOP.Enum()
	store.DeviceProps.RequireFullSync = proto.Bool(false)
	b.cli = whatsmeow.NewClient(device, waLog.Noop)
	// A message is taken note of at WhatsApp only after it was handed over.
	b.cli.SynchronousAck = true
	b.cli.AddEventHandler(b.event)
}

func (b *bridge) do(c command) {
	switch c.Cmd {
	case "login":
		if b.cli.Store.ID != nil {
			b.connect()
			return
		}
		codes, err := b.cli.GetQRChannel(b.ctx)
		if err != nil {
			b.end("failed", "WhatsApp: "+err.Error())
			return
		}
		b.connect()
		go b.codes(codes)
	case "open":
		if b.cli.Store.ID == nil {
			b.end("signed_out", "@removed")
			return
		}
		b.connect()
	case "logout":
		go b.logout()
	case "send":
		b.send(c)
	case "read":
		go b.read(c)
	}
}

func (b *bridge) connect() {
	if err := b.cli.Connect(); err != nil && !errors.Is(err, whatsmeow.ErrAlreadyConnected) {
		b.end("off", "WhatsApp: "+err.Error())
	}
}

func (b *bridge) codes(ch <-chan whatsmeow.QRChannelItem) {
	for i := range ch {
		switch i.Event {
		case whatsmeow.QRChannelEventCode:
			b.say(map[string]any{"ev": "qr", "code": i.Code})
		case "success":
			return
		case "timeout":
			b.end("failed", "@qr_timeout")
			return
		case whatsmeow.QRChannelEventPasskeyRequest:
			b.end("failed", "@passkey")
			return
		case whatsmeow.QRChannelEventError:
			b.end("failed", "WhatsApp: "+i.Error.Error())
			return
		default:
			b.end("failed", "WhatsApp: "+i.Event)
			return
		}
	}
}

func (b *bridge) logout() {
	defer b.end("signed_out", "")
	if b.cli.Store.ID == nil {
		return
	}
	if !b.cli.IsConnected() && b.cli.Connect() != nil {
		return
	}
	if b.cli.WaitForConnection(20 * time.Second) {
		ctx, cancel := context.WithTimeout(b.ctx, 15*time.Second)
		defer cancel()
		_ = b.cli.Logout(ctx)
	}
}

func (b *bridge) send(c command) {
	fail := func(e string) { b.say(map[string]any{"ev": "sent", "message": c.Message, "error": e}) }
	to, err := types.ParseJID(c.Room)
	if err != nil || to.User == "" {
		fail("WhatsApp: no such chat")
		return
	}
	if !b.cli.WaitForConnection(30 * time.Second) {
		fail("WhatsApp: not connected")
		return
	}
	ctx, cancel := context.WithTimeout(b.ctx, 60*time.Second)
	defer cancel()
	r, err := b.cli.SendMessage(ctx, to, &waE2E.Message{Conversation: proto.String(c.Text)})
	if err != nil {
		fail("WhatsApp: " + err.Error())
		return
	}
	b.say(map[string]any{"ev": "sent", "message": c.Message, "id": r.ID})
}

func (b *bridge) read(c command) {
	b.mu.Lock()
	m, ok := b.last[c.Room]
	b.mu.Unlock()
	if !ok || c.ID != "" && c.ID != m.id {
		return
	}
	ctx, cancel := context.WithTimeout(b.ctx, 20*time.Second)
	defer cancel()
	_ = b.cli.MarkRead(ctx, []types.MessageID{m.id}, time.Now(), m.chat, m.sender)
}

func (b *bridge) event(e any) {
	switch e := e.(type) {
	case *events.Connected:
		b.connected()
	case *events.LoggedOut:
		b.end("signed_out", "@removed")
	case *events.TemporaryBan:
		b.end("signed_out", "WhatsApp: "+e.String())
	case *events.StreamReplaced:
		b.end("off", "WhatsApp: connected somewhere else")
	case *events.ClientOutdated:
		b.end("off", "@outdated")
	case *events.ConnectFailure:
		b.end("off", "WhatsApp: "+e.PermanentDisconnectDescription())
	case *events.PairError:
		b.end("failed", "WhatsApp: "+e.Error.Error())
	case *events.JoinedGroup:
		b.group(e.JID, e.Name)
	case *events.GroupInfo:
		if e.Name != nil {
			b.group(e.JID, e.Name.Name)
		}
	case *events.Message:
		if m, ok := b.message(e, false); ok {
			b.say(map[string]any{"ev": "messages", "messages": []message{m}})
		}
	case *events.HistorySync:
		b.history(e.Data)
	}
}

func (b *bridge) group(id types.JID, name string) {
	b.mu.Lock()
	b.groups[id.String()] = name
	b.mu.Unlock()
	b.say(map[string]any{"ev": "rooms", "rooms": []room{{ID: id.String(), Name: name, Kind: "group"}}})
}

func (b *bridge) connected() {
	name := ""
	if id := b.cli.Store.ID; id != nil {
		name = "+" + id.User
		if b.cli.Store.PushName != "" {
			name = b.cli.Store.PushName + " (" + name + ")"
		}
		b.say(map[string]any{"ev": "on", "jid": id.String(), "name": name})
	}
	go func() {
		ctx, cancel := context.WithTimeout(b.ctx, 60*time.Second)
		defer cancel()
		all, err := b.cli.GetJoinedGroups(ctx)
		if err != nil {
			return
		}
		rooms := []room{}
		b.mu.Lock()
		for _, g := range all {
			// A community's own room holds no talk.
			if g.IsParent {
				continue
			}
			if b.groups[g.JID.String()] != g.Name {
				b.groups[g.JID.String()] = g.Name
				rooms = append(rooms, room{ID: g.JID.String(), Name: g.Name, Kind: "group"})
			}
		}
		b.mu.Unlock()
		if len(rooms) > 0 {
			b.say(map[string]any{"ev": "rooms", "rooms": rooms})
		}
	}()
}

// person is somebody's number rather than their hidden id, where it is known: one chat must
// not become two.
func (b *bridge) person(id types.JID, alt types.JID) types.JID {
	id, alt = id.ToNonAD(), alt.ToNonAD()
	if id.Server != types.HiddenUserServer {
		return id
	}
	if alt.Server == types.DefaultUserServer {
		return alt
	}
	if b.cli != nil && b.cli.Store.LIDs != nil {
		if pn, err := b.cli.Store.LIDs.GetPNForLID(b.ctx, id); err == nil && !pn.IsEmpty() {
			return pn.ToNonAD()
		}
	}
	return id
}

func (b *bridge) name(id types.JID, push string) string {
	if b.cli != nil && b.cli.Store.Contacts != nil {
		if c, err := b.cli.Store.Contacts.GetContact(b.ctx, id); err == nil && c.Found {
			for _, n := range []string{c.FullName, c.FirstName, c.BusinessName, c.PushName} {
				if n != "" {
					return n
				}
			}
		}
	}
	if push != "" {
		return push
	}
	if id.Server == types.DefaultUserServer {
		return "+" + id.User
	}
	return id.User
}

func (b *bridge) message(e *events.Message, old bool) (message, bool) {
	i := e.Info
	m := message{ID: i.ID, Mine: i.IsFromMe, At: i.Timestamp.UnixMilli(), Old: old}
	chat := i.Chat
	switch chat.Server {
	case types.GroupServer:
		m.Kind, m.Room = "group", chat.String()
		b.mu.Lock()
		m.RoomName = b.groups[m.Room]
		b.mu.Unlock()
	case types.DefaultUserServer, types.HiddenUserServer:
		alt := i.SenderAlt
		if i.IsFromMe {
			alt = i.RecipientAlt
		}
		who := b.person(chat, alt)
		m.Kind, m.Room = "dm", who.String()
		push := i.PushName
		if i.IsFromMe {
			push = ""
		}
		m.RoomName = b.name(who, push)
	default:
		// Statuses, channels, broadcast lists.
		return m, false
	}
	sender := b.person(i.Sender, i.SenderAlt)
	if !i.IsFromMe {
		m.Author = b.name(sender, i.PushName)
	}
	if p := e.Message.GetProtocolMessage(); p != nil {
		switch p.GetType() {
		case waE2E.ProtocolMessage_REVOKE:
			return message{Room: m.Room, ID: p.GetKey().GetID(), Op: "delete"}, true
		case waE2E.ProtocolMessage_MESSAGE_EDIT:
			t := textOf(p.GetEditedMessage())
			return message{Room: m.Room, ID: p.GetKey().GetID(), Op: "edit", Text: t}, t != ""
		}
		return m, false
	}
	if e.IsViewOnce {
		m.Text = "📎 1×"
	} else {
		m.Text = textOf(e.Message)
	}
	if m.Text == "" {
		return m, false
	}
	if !i.IsFromMe {
		b.mu.Lock()
		if l, ok := b.last[m.Room]; !ok || !i.Timestamp.Before(l.at) {
			b.last[m.Room] = lastMessage{id: i.ID, chat: i.Chat, sender: i.Sender, at: i.Timestamp}
		}
		b.mu.Unlock()
	}
	return m, true
}

func (b *bridge) history(h *waHistorySync.HistorySync) {
	since := time.Now().AddDate(0, 0, -b.days)
	for _, c := range h.GetConversations() {
		chat, err := types.ParseJID(c.GetID())
		if err != nil {
			continue
		}
		if chat.Server == types.GroupServer && c.GetName() != "" {
			b.mu.Lock()
			b.groups[chat.String()] = c.GetName()
			b.mu.Unlock()
		}
		all := []message{}
		// The newest come first.
		for _, w := range c.GetMessages() {
			e, err := b.cli.ParseWebMessage(chat, w.GetMessage())
			if err != nil || e.Info.Timestamp.Before(since) {
				continue
			}
			if m, ok := b.message(e, true); ok && m.Op == "" {
				all = append(all, m)
			}
			if len(all) == perRoom {
				break
			}
		}
		for x, y := 0, len(all)-1; x < y; x, y = x+1, y-1 {
			all[x], all[y] = all[y], all[x]
		}
		if len(all) > 0 {
			b.say(map[string]any{"ev": "messages", "messages": all})
		}
	}
}

// textOf is a message as text; files by name or kind.
func textOf(m *waE2E.Message) string {
	file := func(name, caption string) string {
		if caption == "" {
			return "📎 " + name
		}
		return "📎 " + name + "\n" + caption
	}
	switch {
	case m == nil:
		return ""
	case m.GetConversation() != "":
		return m.GetConversation()
	case m.ExtendedTextMessage != nil:
		return m.GetExtendedTextMessage().GetText()
	case m.ImageMessage != nil:
		return file("photo.jpg", m.GetImageMessage().GetCaption())
	case m.VideoMessage != nil:
		return file("video.mp4", m.GetVideoMessage().GetCaption())
	case m.PtvMessage != nil:
		return file("video.mp4", "")
	case m.AudioMessage != nil:
		return file("audio.ogg", "")
	case m.DocumentMessage != nil:
		n := m.GetDocumentMessage().GetFileName()
		if n == "" {
			n = "file"
		}
		return file(n, m.GetDocumentMessage().GetCaption())
	case m.StickerMessage != nil:
		return "📎 sticker"
	case m.ContactMessage != nil:
		return file("contact: "+m.GetContactMessage().GetDisplayName(), "")
	case m.LocationMessage != nil:
		l := m.GetLocationMessage()
		return strings.TrimSpace(fmt.Sprintf("📍 %s %.5f, %.5f", l.GetName(), l.GetDegreesLatitude(), l.GetDegreesLongitude()))
	case m.PollCreationMessage != nil:
		return "📊 " + m.GetPollCreationMessage().GetName()
	case m.PollCreationMessageV3 != nil:
		return "📊 " + m.GetPollCreationMessageV3().GetName()
	}
	return ""
}
