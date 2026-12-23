#include "windows_shell.h"

#include <flutter/standard_method_codec.h>
#include <shellapi.h>

#include <cwchar>
#include <utility>

#include "resource.h"
#include "utils.h"
#include "winrt_bridge.h"

namespace {

constexpr UINT kTrayIconId = 1;
constexpr UINT kFirstMenuCommand = 1000;

std::wstring Utf16FromUtf8(const std::string& s) {
  if (s.empty()) return std::wstring();
  int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), nullptr, 0);
  if (n <= 0) return std::wstring();
  std::wstring out(static_cast<size_t>(n), L'\0');
  MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), &out[0], n);
  return out;
}

std::string Utf8(const std::wstring& s) { return Utf8FromUtf16(s.c_str()); }

const flutter::EncodableValue* Find(const flutter::EncodableMap& map, const char* key) {
  auto it = map.find(flutter::EncodableValue(key));
  return it == map.end() ? nullptr : &it->second;
}

std::string GetString(const flutter::EncodableMap& map, const char* key) {
  const auto* v = Find(map, key);
  if (v == nullptr) return std::string();
  if (const auto* s = std::get_if<std::string>(v)) return *s;
  return std::string();
}

bool GetBool(const flutter::EncodableMap& map, const char* key, bool fallback) {
  const auto* v = Find(map, key);
  if (v == nullptr) return fallback;
  if (const auto* b = std::get_if<bool>(v)) return *b;
  return fallback;
}

int GetInt(const flutter::EncodableMap& map, const char* key) {
  const auto* v = Find(map, key);
  if (v == nullptr) return 0;
  if (const auto* i = std::get_if<int32_t>(v)) return static_cast<int>(*i);
  if (const auto* l = std::get_if<int64_t>(v)) return static_cast<int>(*l);
  return 0;
}

const flutter::EncodableMap* Args(const flutter::MethodCall<flutter::EncodableValue>& call) {
  return call.arguments() ? std::get_if<flutter::EncodableMap>(call.arguments()) : nullptr;
}

bool IsLink(const std::wstring& s) { return _wcsnicmp(s.c_str(), L"magnup:", 7) == 0; }

HICON LoadSmallIcon(int id) {
  return static_cast<HICON>(LoadImageW(GetModuleHandleW(nullptr), MAKEINTRESOURCEW(id), IMAGE_ICON,
                                       GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON),
                                       LR_DEFAULTCOLOR));
}

}  // namespace

WindowsShell::WindowsShell(flutter::BinaryMessenger* messenger, HWND window) : window_(window) {
  channel_ = std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
      messenger, "magnup/windows", &flutter::StandardMethodCodec::GetInstance());
  channel_->SetMethodCallHandler([this](const auto& call, auto result) { HandleMethodCall(call, std::move(result)); });
  icon_normal_ = LoadSmallIcon(IDI_APP_ICON);
  icon_unread_ = LoadSmallIcon(IDI_TRAY_UNREAD);
  icon_overlay_ = LoadSmallIcon(IDI_OVERLAY_UNREAD);
  // Explorer restarted (the tray icon is gone) / the taskbar button exists.
  taskbar_created_ = RegisterWindowMessageW(L"TaskbarCreated");
  taskbar_button_created_ = RegisterWindowMessageW(L"TaskbarButtonCreated");
}

WindowsShell::~WindowsShell() {
  RemoveTray();
  if (taskbar_ != nullptr) {
    taskbar_->Release();
    taskbar_ = nullptr;
  }
  if (channel_) channel_->SetMethodCallHandler(nullptr);
  for (HICON icon : {icon_normal_, icon_unread_, icon_overlay_}) {
    if (icon != nullptr) DestroyIcon(icon);
  }
}

void WindowsShell::SetLaunchLinks(std::vector<std::wstring> links, bool hidden) {
  launch_links_ = std::move(links);
  start_hidden_ = hidden;
}

void WindowsShell::ShowWindowNow() {
  if (IsIconic(window_)) {
    ShowWindow(window_, SW_RESTORE);
  } else {
    ShowWindow(window_, SW_SHOW);
  }
  SetForegroundWindow(window_);
}

void WindowsShell::DeliverLink(const std::wstring& link) {
  if (!dart_ready_) {
    pending_links_.push_back(link);
    return;
  }
  channel_->InvokeMethod("link", std::make_unique<flutter::EncodableValue>(Utf8(link)));
}

void WindowsShell::HandleMethodCall(const flutter::MethodCall<flutter::EncodableValue>& call,
                                    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string& m = call.method_name();
  const flutter::EncodableMap empty;
  const flutter::EncodableMap& args = Args(call) ? *Args(call) : empty;

  if (m == "init") {
    flutter::EncodableList links;
    for (const auto& l : launch_links_) links.emplace_back(Utf8(l));
    for (const auto& l : pending_links_) links.emplace_back(Utf8(l));
    launch_links_.clear();
    pending_links_.clear();
    dart_ready_ = true;
    flutter::EncodableMap out;
    out[flutter::EncodableValue("links")] = flutter::EncodableValue(links);
    out[flutter::EncodableValue("hidden")] = flutter::EncodableValue(start_hidden_);
    out[flutter::EncodableValue("packaged")] = flutter::EncodableValue(magnup_winrt::HasPackageIdentity());
    result->Success(flutter::EncodableValue(out));
  } else if (m == "tray") {
    tooltip_ = Utf16FromUtf8(GetString(args, "tooltip"));
    if (tooltip_.empty()) tooltip_ = L"Magnup";
    unread_ = GetInt(args, "unread");
    overlay_text_ = Utf16FromUtf8(GetString(args, "overlay"));
    menu_.clear();
    if (const auto* items = Find(args, "items")) {
      if (const auto* list = std::get_if<flutter::EncodableList>(items)) {
        for (const auto& item : *list) {
          if (const auto* map = std::get_if<flutter::EncodableMap>(&item)) menu_.push_back(ParseMenuItem(*map));
        }
      }
    }
    tray_wanted_ = true;
    UpdateTray();
    UpdateOverlay();
    result->Success();
  } else if (m == "closeToTray") {
    close_to_tray_ = GetBool(args, "on", true);
    result->Success();
  } else if (m == "show") {
    ShowWindowNow();
    result->Success();
  } else if (m == "hide") {
    ShowWindow(window_, SW_HIDE);
    result->Success();
  } else if (m == "quit") {
    result->Success();
    Quit();
  } else if (m == "flash") {
    FLASHWINFO f = {};
    f.cbSize = sizeof(f);
    f.hwnd = window_;
    f.dwFlags = GetBool(args, "on", false) ? (FLASHW_ALL | FLASHW_TIMERNOFG) : FLASHW_STOP;
    FlashWindowEx(&f);
    result->Success();
  } else if (m == "wnsChannel" || m == "startup.set" || m == "startup.get") {
    int id = next_reply_++;
    waiting_[id] = std::move(result);
    HWND hwnd = window_;
    auto post = [hwnd, id](std::wstring value, std::wstring error) {
      auto* reply = new Reply{id, std::move(value), std::move(error)};
      if (!PostMessageW(hwnd, kReplyMessage, 0, reinterpret_cast<LPARAM>(reply))) delete reply;
    };
    if (m == "wnsChannel") {
      magnup_winrt::RequestWnsChannel(post);
    } else if (m == "startup.get") {
      magnup_winrt::GetStartupTaskState([post](std::wstring state) { post(std::move(state), L""); });
    } else {
      magnup_winrt::SetStartupTask(GetBool(args, "on", false), [post](std::wstring state) { post(std::move(state), L""); });
    }
  } else {
    result->NotImplemented();
  }
}

WindowsShell::MenuItem WindowsShell::ParseMenuItem(const flutter::EncodableMap& map) {
  MenuItem item;
  item.id = GetString(map, "id");
  item.label = Utf16FromUtf8(GetString(map, "label"));
  item.checked = GetBool(map, "checked", false);
  item.enabled = GetBool(map, "enabled", true);
  item.separator = GetBool(map, "separator", false);
  if (const auto* children = Find(map, "children")) {
    if (const auto* list = std::get_if<flutter::EncodableList>(children)) {
      for (const auto& c : *list) {
        if (const auto* m = std::get_if<flutter::EncodableMap>(&c)) item.children.push_back(ParseMenuItem(*m));
      }
    }
  }
  return item;
}

void WindowsShell::UpdateTray() {
  if (!tray_wanted_) return;
  NOTIFYICONDATAW nid = {};
  nid.cbSize = sizeof(nid);
  nid.hWnd = window_;
  nid.uID = kTrayIconId;
  nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
  nid.uCallbackMessage = kTrayMessage;
  nid.hIcon = (unread_ > 0 && icon_unread_ != nullptr) ? icon_unread_ : icon_normal_;
  wcsncpy_s(nid.szTip, tooltip_.c_str(), _TRUNCATE);
  if (tray_added_) {
    Shell_NotifyIconW(NIM_MODIFY, &nid);
  } else {
    tray_added_ = Shell_NotifyIconW(NIM_ADD, &nid) != FALSE;
  }
}

void WindowsShell::RemoveTray() {
  if (!tray_added_) return;
  NOTIFYICONDATAW nid = {};
  nid.cbSize = sizeof(nid);
  nid.hWnd = window_;
  nid.uID = kTrayIconId;
  Shell_NotifyIconW(NIM_DELETE, &nid);
  tray_added_ = false;
}

void WindowsShell::AppendMenuItems(HMENU menu, const std::vector<MenuItem>& items) {
  for (const auto& item : items) {
    if (item.separator) {
      AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
      continue;
    }
    UINT flags = MF_STRING | (item.enabled ? MF_ENABLED : MF_GRAYED) | (item.checked ? MF_CHECKED : MF_UNCHECKED);
    if (!item.children.empty()) {
      HMENU sub = CreatePopupMenu();
      AppendMenuItems(sub, item.children);
      AppendMenuW(menu, flags | MF_POPUP, reinterpret_cast<UINT_PTR>(sub), item.label.c_str());
      continue;
    }
    UINT command = kFirstMenuCommand + static_cast<UINT>(menu_ids_.size());
    menu_ids_[command] = item.id;
    AppendMenuW(menu, flags, command, item.label.c_str());
  }
}

void WindowsShell::ShowTrayMenu() {
  HMENU menu = CreatePopupMenu();
  if (menu == nullptr) return;
  menu_ids_.clear();
  AppendMenuItems(menu, menu_);
  POINT pt;
  GetCursorPos(&pt);
  // Without this the menu does not close when clicking elsewhere (documented quirk).
  SetForegroundWindow(window_);
  UINT command = static_cast<UINT>(
      TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pt.x, pt.y, 0, window_, nullptr));
  PostMessageW(window_, WM_NULL, 0, 0);
  DestroyMenu(menu);  // also destroys the submenus
  auto it = menu_ids_.find(command);
  if (it == menu_ids_.end()) return;
  const std::string id = it->second;
  // Opening and quitting work even when Dart is busy.
  if (id == "open") {
    ShowWindowNow();
  } else if (id == "quit") {
    Quit();
  } else {
    channel_->InvokeMethod("tray.menu", std::make_unique<flutter::EncodableValue>(id));
  }
}

void WindowsShell::UpdateOverlay() {
  if (taskbar_ == nullptr) return;
  if (unread_ > 0 && icon_overlay_ != nullptr) {
    taskbar_->SetOverlayIcon(window_, icon_overlay_, overlay_text_.c_str());
  } else {
    taskbar_->SetOverlayIcon(window_, nullptr, L"");
  }
}

void WindowsShell::Quit() {
  quitting_ = true;
  RemoveTray();
  // Not from inside a method call: destroying the window stops the engine that is
  // running this very call. The posted message destroys it from the message loop.
  PostMessageW(window_, kQuitMessage, 0, 0);
}

std::optional<LRESULT> WindowsShell::HandleMessage(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
  if (message == WM_CLOSE) {
    // Closing hides the window to the tray (only when there is a tray icon to bring it
    // back), unless the user chose to quit on close.
    if (close_to_tray_ && !quitting_ && tray_added_) {
      ShowWindow(hwnd, SW_HIDE);
      return 0;
    }
    quitting_ = true;
    return std::nullopt;
  }
  if (message == kTrayMessage) {
    switch (LOWORD(lparam)) {
      case WM_LBUTTONUP:
      case WM_LBUTTONDBLCLK:
        ShowWindowNow();
        break;
      case WM_RBUTTONUP:
      case WM_CONTEXTMENU:
        ShowTrayMenu();
        break;
      default:
        break;
    }
    return 0;
  }
  if (message == WM_COPYDATA) {
    const auto* cds = reinterpret_cast<const COPYDATASTRUCT*>(lparam);
    if (cds == nullptr || cds->dwData != kCopyDataLinks) return std::nullopt;
    std::wstring text;
    if (cds->lpData != nullptr && cds->cbData >= sizeof(wchar_t)) {
      text.assign(static_cast<const wchar_t*>(cds->lpData), cds->cbData / sizeof(wchar_t));
    }
    bool any_link = false;
    size_t start = 0;
    while (start <= text.size()) {
      size_t end = text.find(L'\n', start);
      if (end == std::wstring::npos) end = text.size();
      std::wstring part = text.substr(start, end - start);
      while (!part.empty() && (part.back() == L'\0' || part.back() == L'\r')) part.pop_back();
      if (IsLink(part)) {
        any_link = true;
        DeliverLink(part);
      }
      start = end + 1;
    }
    // A plain second launch brings the window back; a link lets Dart decide (declining
    // a call from its toast keeps the window hidden).
    if (!any_link) ShowWindowNow();
    return TRUE;
  }
  if (message == kQuitMessage) {
    DestroyWindow(hwnd);
    return 0;
  }
  if (message == kReplyMessage) {
    std::unique_ptr<Reply> reply(reinterpret_cast<Reply*>(lparam));
    auto it = waiting_.find(reply->id);
    if (it != waiting_.end()) {
      auto result = std::move(it->second);
      waiting_.erase(it);
      if (reply->error.empty()) {
        result->Success(flutter::EncodableValue(Utf8(reply->value)));
      } else {
        result->Error("windows", Utf8(reply->error));
      }
    }
    return 0;
  }
  if (taskbar_created_ != 0 && message == taskbar_created_) {
    tray_added_ = false;
    UpdateTray();
    return std::nullopt;
  }
  if (taskbar_button_created_ != 0 && message == taskbar_button_created_) {
    if (taskbar_ == nullptr) {
      ITaskbarList3* list = nullptr;
      if (SUCCEEDED(CoCreateInstance(CLSID_TaskbarList, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&list)))) {
        if (SUCCEEDED(list->HrInit())) {
          taskbar_ = list;
        } else {
          list->Release();
        }
      }
    }
    UpdateOverlay();
    return std::nullopt;
  }
  if (message == WM_DESTROY) {
    RemoveTray();
  }
  return std::nullopt;
}
