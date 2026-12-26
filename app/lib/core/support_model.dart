// The support centre in the app (5.0, karar 0062, docs/OMNICHANNEL.md, PROTOCOL §41):
// what one account knows of its workspaces, and how server events change it. Pure data,
// no widgets and no network: `magnup_support.dart` fills it, `support_ui.dart` shows it.

import 'dart:convert';

// What comes from the server is read defensively: a field of an unexpected type reads as
// empty instead of throwing inside the event handler.
int _i(Object? v) => v is num ? v.toInt() : 0;
int? _oi(Object? v) => v is num ? v.toInt() : null;
String _s(Object? v) => v is String ? v : '';
Map<String, dynamic>? _m(Object? v) => v is Map ? v.cast<String, dynamic>() : null;
List<Object?> _l(Object? v) => v is List ? v : const [];

/// The objects in a list from the server (anything else in it is skipped).
List<Map<String, dynamic>> supportMaps(Object? v) => [for (final x in _l(v)) if (_m(x) case final m?) m];

/// An object from the server, or null.
Map<String, dynamic>? supportMap(Object? v) => _m(v);

const supportRoles = ['viewer', 'agent', 'admin', 'owner'];

int supportRank(String role) => supportRoles.indexOf(role);

class SupportWs {
  SupportWs(this.id, this.name, this.role, [this.settings = const {}, this.ai = false, this.suspended = false, this.over = false]);
  factory SupportWs.fromJson(Map<String, dynamic> j) => SupportWs(_i(j['id']), _s(j['name']), _s(j['role']), _m(j['settings']) ?? const {}, j['ai'] == true, j['suspended'] == true, j['over'] == true);

  /// Stopped by the server's owner (read only); more conversations this month than planned.
  final bool suspended, over;
  final int id;

  /// The workspace has turned the assistant on.
  final bool ai;
  String name;
  String role;

  /// timezone, hours {days, holidays, auto_reply}, sla {enabled, business_hours, default, urgent, high}.
  Map<String, dynamic> settings;
  bool get canWrite => !suspended && supportRank(role) >= supportRank('agent');
  bool get isAdmin => supportRank(role) >= supportRank('admin');
}

/// A field the workspace defined for its customers or conversations.
class SupportField {
  SupportField(this.key, this.label, this.on, this.type, this.options);
  SupportField.fromJson(Map<String, dynamic> j)
      : key = _s(j['key']),
        label = _s(j['label']),
        on = _s(j['for']),
        type = _s(j['type']),
        options = [for (final o in _l(j['options'])) if (o is String) o];
  final String key, label, on, type;
  final List<String> options;
  Map<String, dynamic> toJson() => {'key': key, 'label': label, 'for': on, 'type': type, if (type == 'list') 'options': options};
}

/// A photo or file of a message; [url] is the server's path (or, from other places, whole).
class SupportFile {
  SupportFile.fromJson(Map<String, dynamic> j)
      : id = _s(j['id']),
        name = _s(j['name']),
        mime = _s(j['mime']),
        url = _s(j['url']),
        size = _i(j['size']),
        width = _oi(j['width']),
        height = _oi(j['height']);
  final String id, name, mime, url;
  final int size;
  final int? width, height;

  String address(String server) => url.startsWith('/') ? '${server.replaceAll(RegExp(r'/+$'), '')}$url' : url;
}

/// A customer's whole record (`support.contact.get`).
class SupportContact {
  SupportContact.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        name = _s(j['name']),
        email = _s(j['email']),
        phone = _s(j['phone']),
        lang = _s(j['lang']),
        attrs = _m(j['attrs']) ?? const {},
        blocked = j['blocked'] == true,
        verified = j['verified'] == true,
        updated = _i(j['updated']),
        inboxes = [for (final x in supportMaps(j['identities'])) _i(x['inbox'])],
        history = [for (final x in supportMaps(j['history'])) SupportConv.fromJson(x)];
  final int id, updated;
  final String name, email, phone, lang;
  final Map<String, dynamic> attrs;

  /// The website signed who they are.
  final bool blocked, verified;

  /// The channels they are known on.
  final List<int> inboxes;
  final List<SupportConv> history;
  String get who => name.isNotEmpty ? name : (email.isNotEmpty ? email : phone);
}

/// Several actions under one name (`support.macro.*`).
class SupportMacro {
  SupportMacro.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        name = _s(j['name']),
        actions = supportMaps(j['actions']);
  final int id;
  final String name;
  final List<Map<String, dynamic>> actions;
}

/// Somebody is writing in a conversation: an agent, or the customer ([user] null).
class SupportTyping {
  SupportTyping(this.user, this.note, this.at);
  final String? user;
  final bool note;
  final int at;
}

class SupportInvite {
  SupportInvite(this.ws, this.name, this.role, this.by);
  factory SupportInvite.fromJson(Map<String, dynamic> j) {
    final ws = _m(j['ws']) ?? const <String, dynamic>{};
    return SupportInvite(_i(ws['id']), _s(ws['name']), _s(j['role']), _s(j['by']));
  }
  final int ws;
  final String name, role, by;
}

class SupportMember {
  SupportMember(this.user, this.displayName, this.role, this.availability);
  factory SupportMember.fromJson(Map<String, dynamic> j) => SupportMember(_s(j['user']), _s(j['display_name']), _s(j['role']), _s(j['availability']));
  final String user, displayName, role, availability;
  String get shown => displayName.isEmpty ? user : displayName;
}

class SupportTeam {
  SupportTeam(this.id, this.name, this.members);
  factory SupportTeam.fromJson(Map<String, dynamic> j) => SupportTeam(_i(j['id']), _s(j['name']), [for (final x in _l(j['members'])) if (x is String) x]);
  final int id;
  final String name;
  final List<String> members;
}

/// An automation rule (PROTOCOL §41 **Automation rules**): kept as the server sends it, so
/// the editor sends back exactly the conditions and actions it did not touch.
class SupportRule {
  SupportRule(this.id, this.name, this.enabled, this.trigger, this.any, this.conditions, this.actions, this.stop, this.runs, this.lastRun, [this.after]);
  factory SupportRule.fromJson(Map<String, dynamic> j) => SupportRule(
        _i(j['id']),
        _s(j['name']),
        j['enabled'] == true,
        _s(j['trigger']),
        j['match'] == 'any',
        supportMaps(j['conditions']),
        supportMaps(j['actions']),
        j['stop'] == true,
        _i(j['runs']),
        _oi(j['last_run']),
        _oi(j['after']),
      );

  /// `conv.waiting`: how many minutes the customer has waited.
  final int? after;
  final int id;
  final String name, trigger;
  final bool enabled, any, stop;
  final List<Map<String, dynamic>> conditions, actions;
  final int runs;
  final int? lastRun;
}

/// One run of a rule: what it did, or why an action was skipped.
class SupportRuleRun {
  SupportRuleRun(this.conversation, this.at, this.trigger, this.limited, this.actions);
  factory SupportRuleRun.fromJson(Map<String, dynamic> j) {
    final r = _m(j['result']) ?? const <String, dynamic>{};
    return SupportRuleRun(_oi(j['conversation']), _i(j['at']), _s(r['trigger']), r['limited'] == true,
        [for (final a in supportMaps(r['actions'])) (_s(a['type']), a['skipped'] is String ? a['skipped'] as String : null)]);
  }
  final int? conversation;
  final int at;
  final String trigger;
  final bool limited;
  final List<(String, String?)> actions;
}

class SupportCanned {
  SupportCanned(this.id, this.short, this.text);
  factory SupportCanned.fromJson(Map<String, dynamic> j) => SupportCanned(_i(j['id']), _s(j['short']), _s(j['text']));
  final int id;
  final String short, text;
}

class SupportTemplate {
  SupportTemplate.fromJson(Map<String, dynamic> j)
      : name = _s(j['name']),
        language = _s(j['language']),
        body = _s(j['body']),
        params = _i(j['params']);
  final String name, language, body;
  final int params;

  /// The text with the parameters filled in (empty ones stay as `{{n}}`).
  String render(List<String> values) {
    var t = body;
    for (var i = 0; i < values.length; i++) {
      if (values[i].trim().isNotEmpty) t = t.replaceAll('{{${i + 1}}}', values[i].trim());
    }
    return t;
  }
}

class SupportInbox {
  SupportInbox.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        kind = _s(j['kind']),
        name = _s(j['name']),
        enabled = j['enabled'] == true,
        hasSecrets = j['has_secrets'] == true,
        statusOk = _m(j['status'])?['ok'] is bool ? _m(j['status'])!['ok'] as bool : null,
        statusError = _s(_m(j['status'])?['error']),
        botUsername = _s(_m(_m(j['status'])?['info'])?['bot_username']),
        widgetKey = _s(_m(j['config'])?['key']),
        address = _s(_m(j['config'])?['address']),
        hookKey = _s(_m(j['config'])?['hook_key']),
        verifyToken = _s(_m(j['config'])?['verify_token']),
        templates = [for (final t in _l(j['templates'])) if (_m(t) case final m?) SupportTemplate.fromJson(m)],
        origins = [for (final o in _l(_m(j['config'])?['origins'])) if (o is String) o],
        greeting = _s(_m(j['config'])?['greeting']),
        color = _s(_m(j['config'])?['color']),
        left = _m(j['config'])?['position'] == 'left',
        calls = _m(j['config'])?['calls'] == true,
        identity = _m(j['config'])?['identity'] == true,
        form = _s(_m(j['config'])?['form']).isEmpty ? 'off' : _s(_m(j['config'])?['form']),
        articles = _m(j['config'])?['articles'] == true,
        replyTime = _m(j['config'])?['reply_time'] != false,
        logo = _s(_m(j['config'])?['logo']),
        restricted = j['restricted'] == true,
        accessUsers = [for (final u in _l(_m(j['access'])?['users'])) if (u is String) u],
        accessTeams = [for (final t in _l(_m(j['access'])?['teams'])) _i(t)],
        branding = _m(j['config'])?['branding'] != false;
  final int id;
  final String kind, name, statusError, botUsername, widgetKey, address, hookKey, verifyToken;

  /// What to enter in Meta's app settings (Webhooks: callback URL and verify token).
  String metaWebhook(String server) {
    final base = server.endsWith('/') ? server.substring(0, server.length - 1) : server;
    return 'Callback URL: $base/support/hooks/meta/$hookKey\nVerify token: $verifyToken';
  }
  final List<String> origins;

  /// The site widget's look: its first words, its colour (#RRGGBB), its corner, "by Magnup".
  final String greeting, color;
  final bool left, branding;

  /// The widget: name and e-mail before the first message (off | optional | required), help
  /// topics, how soon an answer usually comes, a small picture (`data:` address).
  final String form, logo;
  final bool articles, replyTime;

  /// The site signs who its signed-in customers are.
  final bool identity;

  /// Only [accessUsers], the members of [accessTeams] and admins see it.
  final bool restricted;
  final List<String> accessUsers;
  final List<int> accessTeams;

  /// A site's visitors and the agents may talk (sound and video).
  final bool calls;
  final List<SupportTemplate> templates;

  /// The line a business pastes into its website, for this server.
  String widgetSnippet(String server) {
    final base = server.endsWith('/') ? server.substring(0, server.length - 1) : server;
    return '<script src="$base/support/widget.js" data-key="$widgetKey" async></script>';
  }
  final bool enabled, hasSecrets;

  /// null: magnup-omni has not reported yet.
  final bool? statusOk;
}

class SupportConv {
  SupportConv.fromJson(Map<String, dynamic> j, {int? unread})
      : id = _i(j['id']),
        inbox = _i(j['inbox']),
        contactId = _i(_m(j['contact'])?['id']),
        contactName = _s(_m(j['contact'])?['name']),
        contactEmail = _s(_m(j['contact'])?['email']),
        contactPhone = _s(_m(j['contact'])?['phone']),
        verified = _m(j['contact'])?['verified'] == true,
        attrs = _m(j['attrs']) ?? const {},
        hit = _s(_m(j['hit'])?['text']),
        status = _s(j['status']),
        priority = _s(j['priority']),
        assignee = j['assignee'] is String ? j['assignee'] as String : null,
        team = _oi(j['team']),
        subject = _s(j['subject']),
        created = _i(j['created']),
        updated = _i(j['updated']),
        snoozeUntil = _oi(j['snooze_until']),
        labels = [for (final l in _l(j['labels'])) '$l'],
        lastKind = _s(_m(j['last'])?['kind']),
        lastText = _s(_m(j['last'])?['text']),
        lastIncoming = _oi(j['last_incoming']),
        csat = _oi(j['csat']),
        bot = j['bot'] == 'on',
        firstDue = _oi(_m(j['sla'])?['first_due']),
        nextDue = _oi(_m(j['sla'])?['next_due']),
        resolveDue = _oi(_m(j['sla'])?['resolve_due']),
        breached = _i(_m(j['sla'])?['breached']),
        unread = unread ?? _i(j['unread']);

  /// The website vouched for the customer.
  final bool verified;

  /// The conversation's own fields.
  final Map<String, dynamic> attrs;

  /// In a search: the line that matched.
  final String hit;

  final int id, inbox, contactId, created, updated;
  final String contactName, contactEmail, contactPhone, status, priority, subject, lastKind, lastText;
  final String? assignee;
  final int? team, snoozeUntil, lastIncoming, firstDue, nextDue, resolveDue;

  /// The customer's satisfaction rating, 1–5, once they answered the survey.
  final int? csat;

  /// The bot is answering this customer (until a person takes over).
  final bool bot;

  /// Missed SLA deadlines: 1 first response, 2 next response, 4 resolution.
  final int breached;

  /// The nearest SLA deadline still to meet, if any (a reply first, then resolution).
  int? get dueNext {
    final replies = [firstDue, nextDue].whereType<int>().toList()..sort();
    return replies.isNotEmpty ? replies.first : resolveDue;
  }
  final List<String> labels;
  int unread;

  /// What to call the customer: their name, else e-mail, else phone.
  String get who => contactName.isNotEmpty ? contactName : (contactEmail.isNotEmpty ? contactEmail : contactPhone);
}

/// A conversation waiting for me to read it ([SupportData.waiting]).
class SupportWaiting {
  SupportWaiting({required this.mine, required this.unread});

  /// Assigned to me (else: to nobody).
  bool mine;
  int unread;
}

/// Where a note comes from when the team was asked in a chat channel (5.1): the question
/// itself, or an answer to it.
class SupportTeamAsk {
  SupportTeamAsk.fromJson(Map<String, dynamic> j)
      : channel = _s(j['channel']),
        root = _oi(j['root']),
        answer = j['answer'] == true,
        gone = j['gone'] == true,
        filesLeft = _i(j['files_left']);
  final String channel;

  /// The question in the channel; null once the channel is gone.
  final int? root;
  final bool answer;

  /// It was deleted in the channel.
  final bool gone;

  /// Files that were too big to keep here.
  final int filesLeft;
}

class SupportMsg {
  /// The same message, read by the customer.
  SupportMsg seen() => SupportMsg.fromJson({..._json, 'delivery': 'read'});
  final Map<String, dynamic> _json;

  SupportMsg.fromJson(Map<String, dynamic> j)
      : _json = j,
        id = _i(j['id']),
        conversation = _i(j['conversation']),
        kind = _s(j['kind']),
        author = j['author'] is String ? j['author'] as String : null,
        text = _s(j['text']),
        delivery = j['delivery'] is String ? j['delivery'] as String : null,
        error = j['error'] is String ? j['error'] as String : null,
        template = j['template'] is String ? j['template'] as String : null,
        auto = j['auto'] == true,
        via = j['via'] is String ? j['via'] as String : null,
        bot = j['bot'] == true,
        ask = _m(j['ask']) == null ? null : SupportTeamAsk.fromJson(_m(j['ask'])!),
        files = [for (final f in supportMaps(j['files'])) SupportFile.fromJson(f)],
        created = _i(j['created']);
  final List<SupportFile> files;
  final int id, conversation, created;
  final String kind, text;
  final String? author, delivery;

  /// A WhatsApp template's name, when the reply was one.
  final String? template;

  /// Sent by the workspace itself (the out-of-hours reply).
  final bool auto;

  /// Why a reply could not be delivered (from the channel).
  final String? error;

  /// The API key it was written with, if it came through the API.
  final String? via;

  /// The bot's answer.
  final bool bot;

  /// A note that asked the team in a channel, or an answer from there.
  final SupportTeamAsk? ask;
}

/// An article of the workspace: what the assistant and the bot answer from.
class SupportArticle {
  SupportArticle.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        title = _s(j['title']),
        text = _s(j['text']),
        enabled = j['enabled'] != false,
        updated = _i(j['updated']);
  final int id, updated;
  final String title, text;
  final bool enabled;
}

/// The assistant's settings (admins); its key never comes back.
class SupportAi {
  SupportAi.fromJson(Map<String, dynamic> j)
      : url = _s(j['url']),
        model = _s(j['model']),
        hasKey = j['has_key'] == true,
        enabled = j['enabled'] == true,
        mask = j['mask'] != false,
        allowed = j['allowed'] != false,
        monthly = _i(j['monthly']),
        bot = _m(j['bot'])?['enabled'] == true,
        inboxes = {for (final x in _l(_m(j['bot'])?['inboxes'])) _i(x)},
        handoff = _s(_m(j['bot'])?['handoff']),
        calls = _i(_m(j['usage'])?['calls']),
        lastError = j['last_error'] is String ? j['last_error'] as String : null;
  final String url, model, handoff;
  final bool hasKey, enabled, mask, bot;

  /// The server's owner lets workspaces use an assistant.
  final bool allowed;
  final int monthly, calls;
  final Set<int> inboxes;
  final String? lastError;
}

/// An address the workspace's events are sent to (admins).
class SupportWebhook {
  SupportWebhook.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        url = _s(j['url']),
        events = [for (final e in _l(j['events'])) if (e is String) e],
        enabled = j['enabled'] == true,
        disabled = j['disabled'] is String ? j['disabled'] as String : null,
        lastAt = _oi(j['last_at']),
        lastStatus = _oi(j['last_status']),
        lastError = j['last_error'] is String ? j['last_error'] as String : null,
        waiting = _i(j['waiting']);
  final int id, waiting;
  final String url;
  final List<String> events;
  final bool enabled;

  /// Why the server turned it off: `gone` or `failing`.
  final String? disabled;
  final int? lastAt, lastStatus;
  final String? lastError;
}

/// One delivery of a webhook, without what was in it.
class SupportDelivery {
  SupportDelivery.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        event = _s(j['event']),
        status = _s(j['status']),
        attempts = _i(j['attempts']),
        httpStatus = _oi(j['http_status']),
        error = j['error'] is String ? j['error'] as String : null,
        created = _i(j['created']),
        nextAt = _oi(j['next_at']);
  final int id, attempts, created;
  final String event, status;
  final int? httpStatus, nextAt;
  final String? error;
}

/// A key of the workspace's API (admins); its secret is shown once, when it is made.
class SupportApiKey {
  SupportApiKey.fromJson(Map<String, dynamic> j)
      : id = _i(j['id']),
        name = _s(j['name']),
        write = j['access'] == 'write',
        hint = _s(j['hint']),
        user = _s(j['user']),
        expires = _oi(j['expires']),
        lastUsed = _oi(j['last_used']);
  final int id;
  final String name, hint, user;
  final bool write;
  final int? expires, lastUsed;
}

/// Which conversations the list shows.
enum SupportFilter { mine, unassigned, all }

/// What an event means for the user, when it should become a notification.
/// A visitor waiting to be called (`support.call.asked`).
class SupportAsk {
  SupportAsk(this.ws, this.conversation, this.name, this.video);
  final int ws, conversation;
  final String name;
  final bool video;
}

class SupportAlert {
  SupportAlert(this.title, this.body, {this.invite = false, this.sla = false, this.handoff = false, this.ask = false, this.mention = false, this.channel, this.conv});
  final String title, body;
  final bool invite;

  /// The team answered in this channel ([title]: who).
  final String? channel;

  /// An SLA deadline was missed (the app writes the sentence).
  final bool sla;

  /// The bot passed a customer on to a person.
  final bool handoff;

  /// A visitor of the site asks to be called.
  final bool ask;

  /// A colleague named me in a note ([title]: who, [body]: the note).
  final bool mention;

  /// The conversation a click opens.
  final int? conv;
}

class SupportData {
  List<SupportWs> workspaces = [];
  List<SupportInvite> invites = [];
  int? wsId;
  SupportFilter filter = SupportFilter.mine;
  String status = 'open';

  /// Narrower still: a team, a channel, a label, a priority, notes that name me; and words.
  int? byTeam, byInbox;
  String? byLabel, byPriority;
  bool mentioned = false;
  String query = '';
  int get narrowed => [byTeam, byInbox, byLabel, byPriority, if (mentioned) true].whereType<Object>().length;

  /// Conversations chosen for one action on all of them; null: not choosing.
  Set<int>? chosen;

  List<SupportConv> convs = [];
  bool more = false;
  bool loading = false;
  String? error;
  int? openConv;

  /// The chat channel the team was last asked in.
  String? askChannel;

  /// A conversation to open once the workspace has loaded (a notification tapped while the
  /// app was starting).
  int? pendingOpen;
  final Map<int, List<SupportMsg>> messages = {};
  final Map<int, bool> moreMessages = {};
  List<SupportMember> members = [];
  List<SupportCanned> canned = [];
  List<SupportInbox> inboxes = [];
  List<SupportTeam> teams = [];
  List<SupportMacro> macros = [];

  /// Customers' records as last read, by id.
  final Map<int, SupportContact> contacts = {};

  /// Being read (null), or why they could not be: not asked for again by themselves.
  final Map<int, String?> contactAsked = {};

  /// Who is writing, by conversation.
  final Map<int, SupportTyping> typing = {};

  /// My saved views of the list, as the server keeps them.
  List<Map<String, dynamic>> views = [];

  /// The list as it is narrowed now, as a view.
  Map<String, dynamic> view(String name) => {
        'name': name,
        'filter': filter.name,
        'status': status,
        'mentioned': mentioned,
        if (byPriority != null) 'priority': byPriority,
        if (byTeam != null) 'team': byTeam,
        if (byInbox != null) 'inbox': byInbox,
        if (byLabel != null) 'label': byLabel,
      };
  bool shows(Map<String, dynamic> v) => query.isEmpty && const ['filter', 'status', 'priority', 'team', 'inbox', 'label'].every((k) => view('')[k] == v[k]) && mentioned == (v['mentioned'] == true);

  void take(Map<String, dynamic> v) {
    filter = SupportFilter.values.firstWhere((f) => f.name == v['filter'], orElse: () => SupportFilter.all);
    status = _s(v['status']);
    mentioned = v['mentioned'] == true;
    byPriority = v['priority'] is String ? v['priority'] as String : null;
    byLabel = v['label'] is String ? v['label'] as String : null;
    // What is gone (or not mine to see any more) narrows nothing.
    byTeam = teams.any((t) => t.id == v['team']) ? v['team'] as int : null;
    byInbox = inboxes.any((i) => i.id == v['inbox']) ? v['inbox'] as int : null;
    query = '';
  }

  /// `{{contact.name}}` and the like filled in, as the server does for macros and rules.
  String fill(String text, SupportConv c, String agent) {
    if (!text.contains('{{')) return text;
    final k = contacts[c.contactId];
    // The widget's own name for somebody who did not say theirs is not one to greet.
    final name = c.contactName.startsWith('Site · ') ? '' : c.contactName;
    String plain(Object? v) => v == null || v == false ? '' : '$v'.trim();
    String? value(String key) {
      switch (key) {
        case 'contact.name':
          return name;
        case 'contact.first_name':
          return name.split(RegExp(r'\s+')).first;
        case 'contact.email':
          return c.contactEmail;
        case 'contact.phone':
          return c.contactPhone;
        case 'conversation.id':
          return '${c.id}';
        case 'agent.name':
          return agent;
      }
      final dot = key.indexOf('.');
      final on = dot < 0 ? '' : key.substring(0, dot), f = key.substring(dot + 1);
      if ((on != 'contact' && on != 'conversation') || !fields(on).any((x) => x.key == f)) return null;
      return plain((on == 'contact' ? k?.attrs : c.attrs)?[f]);
    }

    return text.replaceAllMapped(RegExp(r'\{\{([^{}|]*)(?:\|([^{}]*))?\}\}'), (m) {
      final v = value(m[1]!.trim());
      return v == null ? m[0]! : (v.isEmpty ? (m[2] ?? '').trim() : v);
    });
  }

  /// What I want to be told: new, reply, mention, sla (absent: yes).
  Map<String, dynamic> notify = {};
  bool wants(String what) => notify[what] != false;

  List<SupportField> fields(String on) => [for (final f in supportMaps(ws?.settings['fields'])) if (f['for'] == on) SupportField.fromJson(f)];

  /// Admins only, loaded when the rules window opens; null until then.
  List<SupportRule>? rules;

  /// Loaded when their page is opened (admins).
  List<SupportWebhook>? webhooks;
  List<SupportApiKey>? apiKeys;
  List<SupportArticle>? articles;

  /// What was being written in each conversation: it stays there when another one is opened.
  final Map<int, String> drafts = {};
  SupportTeam? team(int? id) => teams.where((t) => t.id == id).firstOrNull;

  SupportWs? get ws => workspaces.where((w) => w.id == wsId).firstOrNull;
  SupportInbox? inbox(int id) => inboxes.where((i) => i.id == id).firstOrNull;

  /// WhatsApp lets a business write freely only within 24 hours of the customer's last
  /// message; after that, only an approved template.
  bool windowClosed(SupportConv c, {int? now}) {
    if (inbox(c.inbox)?.kind != 'whatsapp') return false;
    final last = c.lastIncoming;
    return last == null || (now ?? DateTime.now().millisecondsSinceEpoch) - last >= 24 * 3600 * 1000;
  }
  SupportConv? conv(int id) => convs.where((c) => c.id == id).firstOrNull;

  /// Conversations with customer messages I have not read, that are mine or nobody's,
  /// whether or not the list on screen shows them.
  final Map<int, SupportWaiting> waiting = {};

  /// The page's badge: unread customer messages in conversations that are mine or nobody's.
  int unreadFor(String me) => waiting.values.fold(0, (n, w) => n + w.unread);

  /// How many such conversations are mine, or nobody's.
  int waitingCount({required bool mine}) => waiting.values.where((w) => w.mine == mine && w.unread > 0).length;

  /// Follows a conversation's new state: mine, nobody's, or no longer my concern.
  void _track(SupportConv c, String me) {
    final w = waiting[c.id];
    if (w == null) return;
    if (c.status == 'resolved' || (c.assignee != null && c.assignee != me)) {
      waiting.remove(c.id);
    } else {
      w.mine = c.assignee != null;
    }
  }

  void markRead(int id) {
    conv(id)?.unread = 0;
    waiting.remove(id);
  }

  /// Whether a conversation belongs in the list as it is filtered now.
  bool matches(SupportConv c, String me) {
    if (status != 'all' && c.status != status) return false;
    // Words and mentions are the server's to match: what it did not list stays out.
    if ((query.isNotEmpty || mentioned) && conv(c.id) == null) return false;
    if (byTeam != null && c.team != byTeam) return false;
    if (byInbox != null && c.inbox != byInbox) return false;
    if (byPriority != null && c.priority != byPriority) return false;
    if (byLabel != null && !c.labels.any((l) => l.toLowerCase() == byLabel!.toLowerCase())) return false;
    return switch (filter) {
      SupportFilter.mine => c.assignee == me,
      SupportFilter.unassigned => c.assignee == null,
      SupportFilter.all => true,
    };
  }

  /// Everything of the selected workspace goes (another was chosen, or it was left).
  /// Visitors waiting to be called, in any of my workspaces.
  final List<SupportAsk> asks = [];

  void clearWorkspace() {
    convs = [];
    more = false;
    openConv = null;
    waiting.clear();
    messages.clear();
    moreMessages.clear();
    members = [];
    canned = [];
    inboxes = [];
    teams = [];
    rules = null;
    webhooks = null;
    apiKeys = null;
    articles = null;
    drafts.clear();
    macros = [];
    contacts.clear();
    contactAsked.clear();
    typing.clear();
    notify = {};
    views = [];
    askChannel = null;
    byTeam = byInbox = null;
    byLabel = byPriority = null;
    mentioned = false;
    query = '';
    chosen = null;
    error = null;
  }

  void _upsert(SupportConv c, String me) {
    final i = convs.indexWhere((x) => x.id == c.id);
    if (!matches(c, me)) {
      // The open one stays until the user leaves it (it was just resolved or reassigned).
      if (i >= 0 && c.id != openConv) convs.removeAt(i);
      if (i >= 0 && c.id == openConv) convs[i] = c;
      return;
    }
    if (i >= 0) {
      convs[i] = c;
    } else {
      convs.add(c);
    }
    convs.sort((a, b) => b.updated != a.updated ? b.updated.compareTo(a.updated) : b.id.compareTo(a.id));
  }

  /// Applies a `support.*` event. [viewing]: the user is looking at the open conversation
  /// right now (its messages are read as they come). Returns what deserves a notification.
  SupportAlert? apply(String ev, Map<String, dynamic> d, String me, {bool viewing = false}) {
    final w = _oi(d['ws']);
    switch (ev) {
      case 'support.invited':
        final inv = SupportInvite.fromJson(d);
        invites = [...invites.where((x) => x.ws != inv.ws), inv];
        return SupportAlert(inv.name, inv.by, invite: true);
      case 'support.invite.cancelled':
        invites = invites.where((x) => x.ws != w).toList();
      // Of any of my workspaces: somebody is waiting this very minute.
      case 'support.call.asked':
        final id = _i(d['conversation']);
        asks.removeWhere((a) => a.conversation == id);
        if (d['over'] == true || w == null) return null;
        asks.add(SupportAsk(w, id, _s(d['name']), d['video'] == true));
        return SupportAlert(_s(d['name']), '', ask: true, conv: id);
      case 'support.ws.updated':
        final j = _m(d['workspace']);
        if (j == null) return null;
        final nw = SupportWs.fromJson(j);
        final i = workspaces.indexWhere((x) => x.id == nw.id);
        if (i >= 0) {
          workspaces[i] = nw;
        } else {
          workspaces.add(nw);
        }
        invites = invites.where((x) => x.ws != nw.id).toList();
        wsId ??= nw.id;
      case 'support.ws.removed':
        workspaces.removeWhere((x) => x.id == w);
        if (wsId == w) {
          clearWorkspace();
          wsId = workspaces.firstOrNull?.id;
        }
      default:
        // The rest is about one workspace: only the selected one is kept in memory.
        if (w == null || w != wsId) return null;
        return _applyWs(ev, d, me, viewing);
    }
    return null;
  }

  SupportAlert? _applyWs(String ev, Map<String, dynamic> d, String me, bool viewing) {
    switch (ev) {
      case 'support.conv.updated':
        final j = _m(d['conversation']);
        if (j == null) return null;
        final id = _i(j['id']);
        // A new conversation's first message comes just before the conversation itself.
        final c = SupportConv.fromJson(j, unread: conv(id)?.unread ?? waiting[id]?.unread ?? 0);
        _track(c, me);
        _upsert(c, me);
      case 'support.msg.new':
        final j = _m(d['message']);
        if (j == null) return null;
        final m = SupportMsg.fromJson(j);
        final list = messages[m.conversation];
        if (list != null && !list.any((x) => x.id == m.id)) list.add(m);
        // Whoever was writing it has written it.
        final t = typing[m.conversation];
        if (t != null && (m.kind == 'in' ? t.user == null : t.user == m.author)) typing.remove(m.conversation);
        if (m.kind != 'in') return null;
        final c = conv(m.conversation);
        final looking = viewing && openConv == m.conversation;
        if (looking) return null;
        if (c != null) c.unread++;
        // A customer writing to me or to nobody is worth a notification, unless I am reading it.
        final whose = c != null ? c.assignee : (d['assignee'] is String ? d['assignee'] as String : null);
        if (whose != null && whose != me) return null;
        // The bot is answering: `support.bot.handoff` calls if a person is needed.
        if (d['bot'] == true) return null;
        final w = waiting.putIfAbsent(m.conversation, () => SupportWaiting(mine: whose != null, unread: 0));
        w.unread++;
        if (!wants(whose == null ? 'new' : 'reply')) return null;
        return SupportAlert(c?.who ?? _s(d['from']), m.text.isEmpty && m.files.isNotEmpty ? '📎 ${m.files.first.name}' : m.text, conv: m.conversation);
      case 'support.msg.updated':
        final j = _m(d['message']);
        if (j == null) return null;
        final m = SupportMsg.fromJson(j);
        final list = messages[m.conversation];
        final i = list?.indexWhere((x) => x.id == m.id) ?? -1;
        if (i >= 0) list![i] = m;
      case 'support.bot.handoff':
        final j = _m(d['conversation']);
        if (j == null) return null;
        final c = SupportConv.fromJson(j);
        final unread = conv(c.id)?.unread ?? 1;
        _upsert(SupportConv.fromJson(j, unread: unread), me);
        if (c.assignee != null && c.assignee != me) return null;
        if (viewing && openConv == c.id) return null;
        waiting[c.id] = SupportWaiting(mine: c.assignee != null, unread: unread < 1 ? 1 : unread);
        return SupportAlert(c.who, c.lastText, handoff: true, conv: c.id);
      case 'support.sla.missed':
        final j = _m(d['conversation']);
        if (j == null) return null;
        final c = SupportConv.fromJson(j);
        _track(c, me);
        _upsert(SupportConv.fromJson(j, unread: conv(c.id)?.unread ?? waiting[c.id]?.unread ?? 0), me);
        if (c.assignee != null && c.assignee != me || !wants('sla')) return null;
        return SupportAlert(c.who, '', sla: true, conv: c.id);
      // The server tells only whom it concerns, and who wants to know.
      case 'support.mentioned':
        final id = _i(d['conversation']);
        if (viewing && openConv == id) return null;
        return SupportAlert(_s(d['by']), _s(d['text']), mention: true, conv: id);
      case 'support.answered':
        final id = _i(d['conversation']);
        if (viewing && openConv == id) return null;
        return SupportAlert(_s(d['by']), _s(d['text']), channel: _s(d['channel']), conv: id);
      case 'support.typing':
        typing[_i(d['conversation'])] = SupportTyping(d['user'] is String ? d['user'] as String : null, d['note'] == true, DateTime.now().millisecondsSinceEpoch);
      case 'support.conv.seen':
        final upto = _i(d['message']);
        final list = messages[_i(d['conversation'])];
        for (var i = 0; i < (list?.length ?? 0); i++) {
          final m = list![i];
          if (m.kind == 'out' && m.id <= upto && (m.delivery == 'sent' || m.delivery == 'delivered')) list[i] = m.seen();
        }
      case 'support.member.notify':
        notify = _m(d['notify']) ?? {};
      case 'support.member.views':
        views = supportMaps(d['views']);
      case 'support.macros':
        macros = [for (final m in supportMaps(d['macros'])) SupportMacro.fromJson(m)];
      case 'support.conv.removed':
        _forget({for (final x in _l(d['conversations'])) _i(x)});
      case 'support.contact.updated':
        final j = _m(d['contact']);
        if (j == null) return null;
        // Read again when it is next shown: its history is not in the event.
        contacts.remove(_i(j['id']));
        contactAsked.remove(_i(j['id']));
      case 'support.conv.read':
        markRead(_i(d['conversation']));
      case 'support.member.updated':
        final j = _m(d['member']);
        if (j == null) return null;
        final m = SupportMember.fromJson(j);
        members = [...members.where((x) => x.user != m.user), m]..sort((a, b) => a.user.toLowerCase().compareTo(b.user.toLowerCase()));
      case 'support.member.removed':
        members = members.where((x) => x.user != d['user']).toList();
      case 'support.inboxes':
        inboxes = [for (final x in _l(d['inboxes'])) if (_m(x) case final m?) SupportInbox.fromJson(m)];
        // A channel I no longer see (or that is gone) takes its conversations along.
        final left = {for (final i in inboxes) i.id};
        _forget({for (final c in convs) if (!left.contains(c.inbox)) c.id});
        if (byInbox != null && !left.contains(byInbox)) byInbox = null;
      case 'support.canned':
        canned = [for (final x in _l(d['canned'])) if (_m(x) case final m?) SupportCanned.fromJson(m)];
      case 'support.teams':
        teams = [for (final m in supportMaps(d['teams'])) SupportTeam.fromJson(m)];
      case 'support.webhooks':
        webhooks = [for (final m in supportMaps(d['webhooks'])) SupportWebhook.fromJson(m)];
      case 'support.rules':
        rules = [for (final m in supportMaps(d['rules'])) SupportRule.fromJson(m)];
      case 'support.contact.removed':
        contacts.remove(_i(d['contact']));
        contacts.remove(_i(d['into']));
        _forget({for (final x in _l(d['conversations'])) _i(x)});
    }
    return null;
  }

  void _forget(Set<int> gone) {
    if (gone.isEmpty) return;
    convs.removeWhere((c) => gone.contains(c.id));
    for (final id in gone) {
      messages.remove(id);
      waiting.remove(id);
      typing.remove(id);
      chosen?.remove(id);
    }
    if (gone.contains(openConv)) openConv = null;
  }

  /// Canned replies whose shortcut starts with what follows `/` in [text].
  List<SupportCanned> cannedFor(String text) {
    if (!text.startsWith('/') || text.contains(' ') || text.contains('\n')) return const [];
    final q = text.substring(1).toLowerCase();
    return canned.where((c) => c.short.toLowerCase().startsWith(q)).take(8).toList();
  }
}

/// A system line's machine-readable text (`{"event": …}`), or null.
Map<String, dynamic>? supportSystem(String text) {
  try {
    final v = jsonDecode(text);
    return v is Map<String, dynamic> ? v : null;
  } on FormatException {
    return null;
  }
}

/// A duration summary of a report: how many, the median and the average (ms).
class SupportDur {
  SupportDur(this.count, this.median, this.avg);
  factory SupportDur.fromJson(Object? v) {
    final j = _m(v) ?? const <String, dynamic>{};
    return SupportDur(_i(j['count']), _oi(j['median']), _oi(j['avg']));
  }
  final int count;
  final int? median, avg;
}

/// One row of a report's breakdown (an agent, a team or an inbox).
class SupportReportRow {
  SupportReportRow(this.key, this.name, this.kind, this.conversations, this.resolved, this.firstReply, this.resolution, this.csatAnswered, this.csatAvg);
  factory SupportReportRow.fromJson(Map<String, dynamic> j, String key, String name) {
    final c = _m(j['csat']) ?? const <String, dynamic>{};
    return SupportReportRow(key, name, _s(j['kind']), _i(j['conversations']), _i(j['resolved']), SupportDur.fromJson(j['first_reply']), SupportDur.fromJson(j['resolution']),
        _i(c['answered']), c['avg'] is num ? (c['avg'] as num).toDouble() : null);
  }

  /// The agent's username, the team's or inbox's id; '' for "nobody" / "no team".
  final String key, name, kind;
  final int conversations, resolved, csatAnswered;
  final SupportDur firstReply, resolution;
  final double? csatAvg;
}

/// `support.report` (PROTOCOL §41 **Reports**), read defensively.
class SupportReport {
  SupportReport.fromJson(Map<String, dynamic> j)
      : timezone = _s(_m(j['range'])?['timezone']),
        summary = SupportReportRow.fromJson(_m(j['summary']) ?? const {}, '', ''),
        openNow = _i(_m(j['summary'])?['open_now']),
        slaFirst = _pair(_m(_m(j['summary'])?['sla'])?['first']),
        slaResolve = _pair(_m(_m(j['summary'])?['sla'])?['resolve']),
        csatSent = _i(_m(j['summary'])?['csat_sent']),
        botAnswered = _i(_m(_m(j['summary'])?['bot'])?['answered']),
        botAlone = _i(_m(_m(j['summary'])?['bot'])?['alone']),
        csatDistribution = [for (var i = 0; i < 5; i++) _i(_l(_m(j['summary'])?['csat_distribution']).elementAtOrNull(i))],
        daily = [for (final d in supportMaps(j['daily'])) (_s(d['day']), _i(d['created']), _i(d['resolved']))],
        heatmap = [for (var d = 0; d < 7; d++) [for (var h = 0; h < 24; h++) _i(_l(_l(j['heatmap']).elementAtOrNull(d)).elementAtOrNull(h))]],
        agents = [for (final a in supportMaps(j['agents'])) SupportReportRow.fromJson(a, _s(a['user']), _s(a['user']))],
        teams = [for (final t in supportMaps(j['teams'])) SupportReportRow.fromJson(t, t['team'] == null ? '' : '${t['team']}', _s(t['name']))],
        inboxes = [for (final i in supportMaps(j['inboxes'])) SupportReportRow.fromJson(i, '${i['inbox']}', _s(i['name']))],
        labels = [for (final l in supportMaps(j['labels'])) (_s(l['label']), _i(l['conversations']))];

  static (int, int) _pair(Map<String, dynamic>? j) => (_i(j?['tracked']), _i(j?['met']));

  final String timezone;

  /// Totals: conversations started, resolved, durations and ratings.
  final SupportReportRow summary;
  final int openNow, csatSent;

  /// Conversations the bot answered in, and those no person had to.
  final int botAnswered, botAlone;

  /// SLA deadlines decided in the range: (tracked, met).
  final (int, int) slaFirst, slaResolve;
  final List<int> csatDistribution;
  final List<(String, int, int)> daily;

  /// Customer messages: weekday (Monday first) × hour, in the workspace's time zone.
  final List<List<int>> heatmap;
  final List<SupportReportRow> agents, teams, inboxes;
  final List<(String, int)> labels;
}
