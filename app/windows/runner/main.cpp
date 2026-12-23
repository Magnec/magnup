#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <windows.h>
#include <shellapi.h>

#include <string>
#include <vector>

#include "flutter_window.h"
#include "utils.h"
#include "windows_shell.h"
#include "winrt_bridge.h"

namespace {

// The `magnup://` links on the command line (protocol activation passes the URI as an
// argument), and the one from the package activation if it is not there already.
std::vector<std::wstring> LaunchLinks(bool* autostart) {
  std::vector<std::wstring> links;
  int argc = 0;
  wchar_t** argv = ::CommandLineToArgvW(::GetCommandLineW(), &argc);
  if (argv != nullptr) {
    for (int i = 1; i < argc; i++) {
      std::wstring a = argv[i];
      if (_wcsnicmp(a.c_str(), L"magnup:", 7) == 0) links.push_back(a);
      if (a == L"--autostart") *autostart = true;
    }
    ::LocalFree(argv);
  }
  std::wstring activated = magnup_winrt::ActivationUri();
  if (!activated.empty()) {
    bool seen = false;
    for (const auto& l : links) seen = seen || _wcsicmp(l.c_str(), activated.c_str()) == 0;
    if (!seen) links.push_back(activated);
  }
  return links;
}

// Another Magnup is running: hand it the links (or just "show yourself") and leave.
bool ForwardToRunningInstance(const std::vector<std::wstring>& links) {
  HWND other = ::FindWindowW(kMagnupWindowClassName, nullptr);
  if (other == nullptr) return false;
  DWORD pid = 0;
  ::GetWindowThreadProcessId(other, &pid);
  // This process was just started by the user, so it may give the other one the right
  // to come to the front.
  if (pid != 0) ::AllowSetForegroundWindow(pid);
  std::wstring text;
  for (const auto& l : links) {
    if (!text.empty()) text += L'\n';
    text += l;
  }
  COPYDATASTRUCT cds = {};
  cds.dwData = WindowsShell::kCopyDataLinks;
  cds.cbData = static_cast<DWORD>((text.size() + 1) * sizeof(wchar_t));
  cds.lpData = const_cast<wchar_t*>(text.c_str());
  DWORD_PTR answer = 0;
  ::SendMessageTimeoutW(other, WM_COPYDATA, 0, reinterpret_cast<LPARAM>(&cds), SMTO_ABORTIFHUNG, 5000, &answer);
  return true;
}

}  // namespace

int APIENTRY wWinMain(_In_ HINSTANCE instance, _In_opt_ HINSTANCE prev,
                      _In_ wchar_t *command_line, _In_ int show_command) {
  // Attach to console when present (e.g., 'flutter run') or create a
  // new console when running with a debugger.
  if (!::AttachConsole(ATTACH_PARENT_PROCESS) && ::IsDebuggerPresent()) {
    CreateAndAttachConsole();
  }

  // Initialize COM, so that it is available for use in the library and/or
  // plugins.
  ::CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);

  bool autostart = false;
  std::vector<std::wstring> links = LaunchLinks(&autostart);

  // One Magnup per user session: a second launch (a toast, the Start menu) goes to the
  // running one. The mutex is held until this process ends.
  HANDLE single = ::CreateMutexW(nullptr, TRUE, L"Local\\Magnup.Windows.App");
  if (single != nullptr && ::GetLastError() == ERROR_ALREADY_EXISTS) {
    // The other instance may still be starting: try for a moment before giving up.
    for (int i = 0; i < 20; i++) {
      if (ForwardToRunningInstance(links)) {
        ::CloseHandle(single);
        ::CoUninitialize();
        return EXIT_SUCCESS;
      }
      ::Sleep(250);
    }
  }

  // Started at sign-in (the package's startup task), or only to decline a call from its
  // toast: stay in the tray.
  bool hidden = autostart || magnup_winrt::LaunchedByStartupTask();
  for (const auto& l : links) {
    if (l.find(L"action=decline") != std::wstring::npos) hidden = true;
  }

  flutter::DartProject project(L"data");

  std::vector<std::string> command_line_arguments =
      GetCommandLineArguments();

  project.set_dart_entrypoint_arguments(std::move(command_line_arguments));

  FlutterWindow window(project, links, hidden);
  Win32Window::Point origin(10, 10);
  Win32Window::Size size(1280, 720);
  if (!window.Create(L"Magnup", origin, size)) {
    return EXIT_FAILURE;
  }
  window.SetQuitOnClose(true);

  ::MSG msg;
  while (::GetMessage(&msg, nullptr, 0, 0)) {
    ::TranslateMessage(&msg);
    ::DispatchMessage(&msg);
  }

  if (single != nullptr) ::CloseHandle(single);
  ::CoUninitialize();
  return EXIT_SUCCESS;
}
