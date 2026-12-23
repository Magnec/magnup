#ifndef RUNNER_WINDOWS_SHELL_H_
#define RUNNER_WINDOWS_SHELL_H_

// The Windows-only parts of the app shell (karar 0058, docs/WINDOWS.md), on the method
// channel "magnup/windows":
//
// - the notification-area (tray) icon and its menu; closing the window hides it to the
//   tray unless the user chose to quit instead;
// - the unread mark on the tray icon and on the taskbar button;
// - `magnup://` links (toasts from WNS, a second launch) handed to Dart;
// - the WNS channel URI and the startup task (both need the MSIX package identity).

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <flutter/method_result.h>
#include <shobjidl.h>
#include <windows.h>

#include <map>
#include <memory>
#include <optional>
#include <string>
#include <vector>

class WindowsShell {
 public:
  // Posted to the window by worker threads (WNS, startup task): LPARAM is a
  // `WindowsShell::Reply*` the shell takes over.
  static constexpr UINT kReplyMessage = WM_APP + 0x31;
  // The tray icon's callback message.
  static constexpr UINT kTrayMessage = WM_APP + 0x32;
  // Posted by Quit(): the window is destroyed from the message loop.
  static constexpr UINT kQuitMessage = WM_APP + 0x33;
  // WM_COPYDATA tag for links forwarded by a second instance.
  static constexpr ULONG_PTR kCopyDataLinks = 0x4D474E50;  // "MGNP"

  struct Reply {
    int id;
    std::wstring value;
    std::wstring error;
  };

  WindowsShell(flutter::BinaryMessenger* messenger, HWND window);
  ~WindowsShell();

  WindowsShell(const WindowsShell&) = delete;
  WindowsShell& operator=(const WindowsShell&) = delete;

  // Window messages the shell handles (close to tray, tray clicks, forwarded links,
  // worker replies). Returns a result when handled.
  std::optional<LRESULT> HandleMessage(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);

  // Links this process was started with; given to Dart in `init`.
  void SetLaunchLinks(std::vector<std::wstring> links, bool hidden);

  // Shows the window and brings it to the front.
  void ShowWindowNow();

 private:
  struct MenuItem {
    std::string id;
    std::wstring label;
    bool checked = false;
    bool enabled = true;
    bool separator = false;
    std::vector<MenuItem> children;
  };

  void HandleMethodCall(const flutter::MethodCall<flutter::EncodableValue>& call,
                        std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);
  void DeliverLink(const std::wstring& link);
  void UpdateTray();
  void RemoveTray();
  void ShowTrayMenu();
  void AppendMenuItems(HMENU menu, const std::vector<MenuItem>& items);
  void UpdateOverlay();
  void Quit();
  static MenuItem ParseMenuItem(const flutter::EncodableMap& map);

  HWND window_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;

  // Set by Dart: what closing the window does.
  bool close_to_tray_ = true;
  bool quitting_ = false;
  bool dart_ready_ = false;
  bool start_hidden_ = false;
  std::vector<std::wstring> launch_links_;
  std::vector<std::wstring> pending_links_;

  // Tray.
  bool tray_added_ = false;
  bool tray_wanted_ = false;
  std::wstring tooltip_ = L"Magnup";
  int unread_ = 0;
  std::wstring overlay_text_;
  std::vector<MenuItem> menu_;
  std::map<UINT, std::string> menu_ids_;
  HICON icon_normal_ = nullptr;
  HICON icon_unread_ = nullptr;
  HICON icon_overlay_ = nullptr;
  UINT taskbar_created_ = 0;
  UINT taskbar_button_created_ = 0;
  ITaskbarList3* taskbar_ = nullptr;

  // Method results waiting for a worker thread.
  int next_reply_ = 1;
  std::map<int, std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>> waiting_;
};

#endif  // RUNNER_WINDOWS_SHELL_H_
