// The screen sweep, dialogs and menus (docs/ARAYUZ-DENETIMI.md): each one opened on a blank
// page at every size, text size and language of test/ui_sweep/harness.dart. A dialog's own
// buttons must be on screen, not covered and finger sized.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:magnup/core/app_state.dart';
import 'package:magnup/core/models.dart';
import 'package:magnup/ui/account_ui.dart';
import 'package:magnup/ui/channel_list_dialog.dart';
import 'package:magnup/ui/channel_settings_dialog.dart';
import 'package:magnup/ui/composer_actions.dart';
import 'package:magnup/ui/e2ee_ui.dart';
import 'package:magnup/ui/events_ui.dart';
import 'package:magnup/ui/games_ui.dart';
import 'package:magnup/ui/ignore_dialog.dart';
import 'package:magnup/ui/irc_oper.dart';
import 'package:magnup/ui/magnup_people.dart';
import 'package:magnup/ui/magnup_sidebar.dart';
import 'package:magnup/ui/magnup_ui.dart';
import 'package:magnup/ui/media_tab.dart';
import 'package:magnup/ui/member_menu.dart';
import 'package:magnup/ui/moderation_ui.dart';
import 'package:magnup/ui/notifications_ui.dart';
import 'package:magnup/ui/privacy_ui.dart';
import 'package:magnup/ui/purge_ui.dart';
import 'package:magnup/ui/quick_switcher.dart';
import 'package:magnup/ui/radio_ui.dart';
import 'package:magnup/ui/rail_folders.dart';
import 'package:magnup/ui/saved_messages.dart';
import 'package:magnup/ui/server_dialog.dart';
import 'package:magnup/ui/server_settings.dart';
import 'package:magnup/ui/server_tour.dart';
import 'package:magnup/ui/templates_ui.dart';
import 'package:magnup/ui/theme.dart';
import 'package:magnup/ui/theme_page.dart';
import 'package:magnup/ui/welcome_ui.dart';
import 'package:magnup/ui/whats_new.dart';
import 'package:magnup/ui/whois_dialog.dart';

import 'okey101_layout_test.dart' show loadFonts;
import 'ui_sweep/harness.dart';

AccountSession _s(AppState app) => app.sessions['m']!;
Buffer _b(AppState app, [String name = '#genel']) => _s(app).buffer(name);

/// #genel encrypted (4.2).
AppState _encrypted() {
  final app = fakeMagnup();
  _b(app).e2eeChannel = {'id': 'c1', 'epoch': 2, 'since': DateTime(2026, 12, 1).millisecondsSinceEpoch, 'by': 'deniz'};
  return app;
}

/// A server with games.
AppState _games() {
  final app = fakeMagnup();
  _s(app).gameKinds = [
    {'key': 'okey', 'name': 'Okey', 'min': 4, 'max': 4, 'times': [30, 60], 'default_time': 30, 'options': <Object>[]},
    {'key': 'tavla', 'name': 'Tavla', 'min': 2, 'max': 2, 'options': [
      {'key': 'points', 'label': 'Kaç sayıya', 'type': 'choice', 'choices': [3, 5, 7], 'default': 5},
    ]},
    {'key': 'chess', 'name': 'Satranç', 'min': 2, 'max': 2},
  ];
  return app;
}

void main() {
  setUpAll(loadFonts);

  // Most dialogs: the phone sizes at the largest text, and the desktop (full: false); the
  // ones people meet most get every size.
  SweepCase d(String name, Future<void> Function(BuildContext c, AppState app) open, {AppState Function()? app, bool full = false, List<Finder Function()> actions = const []}) =>
      SweepCase(name, app: app ?? fakeMagnup, open: open, full: full, actions: actions);

  sweep([
    d('sunucu ekle: tür seçimi', (c, _) => showServerDialog(c), full: true),
    d('Magnup sunucusu ekle', (c, _) => showMagnupAddDialog(c), full: true),
    d('Magnup sunucusunu düzenle', (c, a) => showMagnupEditDialog(c, _s(a))),
    d('IRC sunucusu düzenle', (c, a) => showServerDialog(c, existing: a.sessions['i']!.info), app: fakeIrc, full: true),
    d('Neler yeni (4.2)', (c, _) => showWhatsNew(c), full: true),
    d('kaydedilen mesajlar', (c, _) => showSavedMessages(c), full: true),
    d('medya ve dosyalar', (c, _) => showMediaTab(c, 'm', '#genel'), full: true),
    d('kanal listesi', (c, _) => showChannelListDialog(c, 'm'), full: true),
    d('kanal ayarları (IRC)', (c, _) => showChannelSettings(c, 'i', '#sohbet'), app: fakeIrc),
    d('kanal ayarları (Magnup)', (c, _) => showMagnupChannelSettings(c, 'm', '#genel')),
    d('kanal aç', (c, a) => showCreateChannelDialog(c, _s(a)), full: true),
    d('etkinlik', (c, a) => showEventDialog(c, _s(a))),
    d('anket', (c, a) => showPollDialog(c, _s(a), _b(a))),
    d('zamanlanmış mesajlar', (c, _) => showScheduledDialog(c, 'm')),
    d('sonra gönder: zaman', (c, _) => pickLaterTime(c)),
    d('forum gönderisi', (c, a) => showForumPostDialog(c, _s(a), _b(a), const ['soru', 'duyuru'])),
    d('şikâyet et', (c, _) => showReportDialog(c, 'm', user: 'kerem', excerpt: 'Uzun bir mesaj alıntısı burada duruyor')),
    d('kurallar', (c, _) => showRulesDialog(c, 'm')),
    d('yok sayılanlar', (c, _) => showIgnoreDialog(c, 'i'), app: fakeIrc),
    d('hesap', (c, _) => showAccountDialog(c, 'm')),
    d('iki adımlı doğrulama kodu', (c, _) => askTotpCode(c), full: true),
    d('hızlı geçiş', (c, _) => showQuickSwitcher(c)),
    d('whois (IRC)', (c, _) => showWhoisDialog(c, 'i', 'ayse'), app: fakeIrc),
    d('Magnup profili', (c, _) => showMagnupProfile(c, 'm', 'kerem'), full: true),
    d('rol seç', (c, _) => showRolePicker(c, 'm', 'kerem', const [])),
    d('engelle onayı', (c, _) => confirmBlock(c, 'zeynep_uzun_bir_kullanici_adi'), full: true),
    d('kaybolan mesajlar', (c, a) => showDisappearPicker(c, _s(a), _b(a))),
    d('geçiş anahtarları', (c, _) => showPasskeys(c, 'm')),
    d('toplu silme', (c, a) => showPurgeDialog(c, _s(a), _b(a))),
    d('radyo istasyonları', (c, a) => showStationsDialog(c, _s(a))),
    d('klasöre ekle', (c, a) => showAddToFolderDialog(c, a, 'm')),
    d('sunucu ayarları', (c, _) => showMagnupServerSettings(c, 'm'), full: true),
    d('sunucu turu', (c, _) => showServerTour(c, 'm'), full: true),
    d('hazır metinler', (c, _) => showTemplatePicker(c, 'm')),
    d('renk seç', (c, _) => showColorPicker(c, MagnupColors.accent, 'Vurgu rengi')),
    d('temayı paylaş', (c, _) => showShareThemeDialog(c, MagnupColors.palette)),
    d('tema içe aktar', (c, _) => showImportThemeDialog(c)),
    d('karşılama penceresi', (c, _) => showWelcomeDialog(c, 'm'), full: true),
    d('IRC operatör girişi', (c, _) => showOperLogin(c, 'i'), app: fakeIrc),
    d('uçtan uca şifreleme bilgisi', (c, a) => showE2eeInfo(c, _s(a), _b(a, 'zeynep_uzun_bir_kullanici_adi'))),
    d('kanal şifrelemesini aç (4.2)', (c, a) => showChannelE2eeEnable(c, _s(a), _b(a)), full: true),
    d('kanal şifrelemesi bilgisi (4.2)', (c, a) => showChannelE2eeInfo(c, _s(a), _b(a)), app: _encrypted),
    d('şifreleme kurulumu', (c, _) => showE2eeSetup(c, 'm'), full: true),
    d('şifreleme kilidini aç', (c, _) => showE2eeUnlock(c, 'm'), full: true),
    d('masa aç', (c, _) => showCreateTable(c, 'm'), app: _games, full: true),
    d('bildirimler', (c, _) => openNotifications(c), full: true),
    d('üye menüsü (Magnup)', (c, _) => showMemberMenu(c, position: const Offset(200, 200), accountId: 'm', nick: 'kerem', channel: '#genel'), actions: [
      () => find.byWidgetPredicate((w) => w is PopupMenuItem<String> && w.enabled).first,
    ]),
  ]);
}
