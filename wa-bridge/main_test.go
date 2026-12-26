package main

import (
	"bytes"
	"context"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"go.mau.fi/whatsmeow/proto/waCommon"
	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	"google.golang.org/protobuf/proto"
)

func newBridge(out *bytes.Buffer) *bridge {
	return &bridge{ctx: context.Background(), days: 7, enc: json.NewEncoder(out), done: make(chan int, 1), last: map[string]lastMessage{}, groups: map[string]string{"1-2@g.us": "Aile"}}
}

func said(chat, sender string, mine bool, m *waE2E.Message) *events.Message {
	c, _ := types.ParseJID(chat)
	s, _ := types.ParseJID(sender)
	return &events.Message{Info: types.MessageInfo{MessageSource: types.MessageSource{Chat: c, Sender: s, IsFromMe: mine, IsGroup: c.Server == types.GroupServer}, ID: "X", PushName: "Ali", Timestamp: time.UnixMilli(5000)}, Message: m}
}

func TestMessages(t *testing.T) {
	b := newBridge(&bytes.Buffer{})
	text := &waE2E.Message{Conversation: proto.String("selam")}
	m, ok := b.message(said("905321112233@s.whatsapp.net", "905321112233:4@s.whatsapp.net", false, text), false)
	if !ok || m.Room != "905321112233@s.whatsapp.net" || m.RoomName != "Ali" || m.Author != "Ali" || m.Kind != "dm" || m.At != 5000 || m.Mine {
		t.Fatalf("%+v", m)
	}
	if b.last[m.Room].id != "X" {
		t.Fatal("what is read is not known")
	}
	m, _ = b.message(said("905321112233@s.whatsapp.net", "905550000000@s.whatsapp.net", true, text), false)
	if !m.Mine || m.Author != "" || m.RoomName != "+905321112233" {
		t.Fatalf("%+v", m)
	}
	m, _ = b.message(said("1-2@g.us", "905321112233@s.whatsapp.net", false, text), false)
	if m.Kind != "group" || m.RoomName != "Aile" || m.Author != "Ali" {
		t.Fatalf("%+v", m)
	}
	// Somebody's hidden id, with their number beside it: the same chat.
	e := said("77777@lid", "77777@lid", false, text)
	e.Info.SenderAlt, _ = types.ParseJID("905321112233@s.whatsapp.net")
	if m, _ = b.message(e, false); m.Room != "905321112233@s.whatsapp.net" {
		t.Fatalf("%+v", m)
	}
	for _, other := range []string{"status@broadcast", "123@newsletter"} {
		if _, ok := b.message(said(other, "905321112233@s.whatsapp.net", false, text), false); ok {
			t.Fatal(other)
		}
	}
	gone := &waE2E.Message{ProtocolMessage: &waE2E.ProtocolMessage{Type: waE2E.ProtocolMessage_REVOKE.Enum(), Key: &waCommon.MessageKey{ID: proto.String("Y")}}}
	if m, _ = b.message(said("1-2@g.us", "905321112233@s.whatsapp.net", false, gone), false); m.Op != "delete" || m.ID != "Y" {
		t.Fatalf("%+v", m)
	}
	edit := &waE2E.Message{ProtocolMessage: &waE2E.ProtocolMessage{Type: waE2E.ProtocolMessage_MESSAGE_EDIT.Enum(), Key: &waCommon.MessageKey{ID: proto.String("Y")}, EditedMessage: &waE2E.Message{Conversation: proto.String("düzeldi")}}}
	if m, _ = b.message(said("1-2@g.us", "905321112233@s.whatsapp.net", false, edit), false); m.Op != "edit" || m.Text != "düzeldi" {
		t.Fatalf("%+v", m)
	}
	once := said("1-2@g.us", "905321112233@s.whatsapp.net", false, &waE2E.Message{ImageMessage: &waE2E.ImageMessage{Caption: proto.String("gizli")}})
	once.IsViewOnce = true
	if m, _ = b.message(once, false); strings.Contains(m.Text, "gizli") {
		t.Fatal("something to be seen once was kept")
	}
}

func TestText(t *testing.T) {
	for want, m := range map[string]*waE2E.Message{
		"":                        nil,
		"📎 fatura.pdf\nburada":    {DocumentMessage: &waE2E.DocumentMessage{FileName: proto.String("fatura.pdf"), Caption: proto.String("burada")}},
		"📎 photo.jpg":             {ImageMessage: &waE2E.ImageMessage{}},
		"📍 Ev 41.00000, 29.00000": {LocationMessage: &waE2E.LocationMessage{Name: proto.String("Ev"), DegreesLatitude: proto.Float64(41), DegreesLongitude: proto.Float64(29)}},
	} {
		if got := textOf(m); got != want {
			t.Errorf("%q, not %q", got, want)
		}
	}
}

func TestStore(t *testing.T) {
	p := filepath.Join(t.TempDir(), "1.db")
	c, err := open(context.Background(), p)
	if err != nil {
		t.Fatal(err)
	}
	defer c.Close()
	d, err := c.GetFirstDevice(context.Background())
	if err != nil || d.ID != nil {
		t.Fatal(d, err)
	}
	s, _ := os.Stat(p)
	if s.Mode().Perm() != 0o600 {
		t.Fatal(s.Mode())
	}
	var out bytes.Buffer
	b := newBridge(&out)
	b.use(d)
	// Never linked: said so, without touching the network.
	b.do(command{Cmd: "open"})
	if !strings.Contains(out.String(), `"ev":"signed_out"`) || <-b.done != 0 {
		t.Fatal(out.String())
	}
}
