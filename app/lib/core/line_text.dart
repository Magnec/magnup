// Turkish text for channel events, shared by live events and loaded history.
// Join/leave texts are "nick, ..." so the UI can color the nick part.
import '../l10n/l10n.dart';


String _why(Object? reason) {
  final r = reason as String?;
  return r == null || r.isEmpty ? '' : ' ($r)';
}

String joinText(Map<String, dynamic> k) =>
    k['is_self'] == true ? l10n.evJoinSelf(k['channel']) : l10n.evJoin(k['nick']);

String partText(Map<String, dynamic> k) =>
    k['is_self'] == true ? l10n.evPartSelf : l10n.evPart(k['nick'], _why(k['reason']));

String quitText(Map<String, dynamic> k) => l10n.evQuit(k['nick'], _why(k['reason']));

String kickText(Map<String, dynamic> k) => k['is_self'] == true
    ? l10n.evKickSelf(k['by'], _why(k['reason']))
    : l10n.evKick(k['by'], k['nick'], _why(k['reason']));

String nickText(Map<String, dynamic> k) => l10n.evNick(k['old'], k['new']);

String topicText(Map<String, dynamic> k) => l10n.evTopic(k['set_by'], k['topic'] ?? l10n.evTopicEmpty);

String modeText(Map<String, dynamic> k) => l10n.evMode(k['by'], k['modes']);
