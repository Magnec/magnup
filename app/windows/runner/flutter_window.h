#ifndef RUNNER_FLUTTER_WINDOW_H_
#define RUNNER_FLUTTER_WINDOW_H_

#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>

#include <memory>
#include <string>
#include <vector>

#include "passkeys_win.h"
#include "win32_window.h"
#include "windows_shell.h"

// The window that hosts the Flutter view, with Magnup's Windows shell (tray, links,
// WNS; windows_shell.h).
class FlutterWindow : public Win32Window {
 public:
  // Creates a new FlutterWindow hosting a Flutter view running |project|. `links` are
  // the `magnup://` links this process was started with; `start_hidden` keeps the
  // window in the tray (started at sign-in, or to decline a call from its toast).
  FlutterWindow(const flutter::DartProject& project, std::vector<std::wstring> links, bool start_hidden);
  virtual ~FlutterWindow();

 protected:
  // Win32Window:
  bool OnCreate() override;
  void OnDestroy() override;
  LRESULT MessageHandler(HWND window, UINT const message, WPARAM const wparam,
                         LPARAM const lparam) noexcept override;

 private:
  // The project to run.
  flutter::DartProject project_;

  // The Flutter instance hosted by this window.
  std::unique_ptr<flutter::FlutterViewController> flutter_controller_;

  // Tray, links, WNS; destroyed before the controller (it holds a channel).
  std::unique_ptr<WindowsShell> shell_;
  // Passkeys (Windows Hello, passkeys_win.h); also destroyed before the controller.
  std::unique_ptr<Passkeys> passkeys_;
  std::vector<std::wstring> links_;
  bool start_hidden_;
};

#endif  // RUNNER_FLUTTER_WINDOW_H_
