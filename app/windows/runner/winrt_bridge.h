#ifndef RUNNER_WINRT_BRIDGE_H_
#define RUNNER_WINRT_BRIDGE_H_

// The Windows Runtime calls the app needs, behind plain C++ types. They are compiled in
// their own library (magnup_winrt, C++/WinRT with exceptions) so the runner keeps
// Flutter's standard build settings. Everything here needs the MSIX package identity;
// without it (a plain `flutter run`) the calls report "unpackaged".

#include <functional>
#include <string>

namespace magnup_winrt {

// Whether the process runs with a package identity (installed from the MSIX).
bool HasPackageIdentity();

// Asks Windows for this app's WNS channel URI on a worker thread and calls `done` there
// with (uri, "") or ("", error). Errors: "unpackaged", or "failed:0x8XXXXXXX".
void RequestWnsChannel(std::function<void(std::wstring uri, std::wstring error)> done);

// The state of the package's startup task (MSIX manifest, `MagnupStartup`), on a worker
// thread: `done` gets "enabled", "disabled", "disabledByUser", "disabledByPolicy",
// "enabledByPolicy", "unpackaged" or "error".
void GetStartupTaskState(std::function<void(std::wstring state)> done);

// Turns the startup task on or off on a worker thread; `done` gets the new state (as
// above). Windows does not let an app turn it on again after the user turned it off in
// Settings (then the state stays "disabledByUser").
void SetStartupTask(bool on, std::function<void(std::wstring state)> done);

// Whether this launch came from the startup task (sign-in): the app starts in the tray.
bool LaunchedByStartupTask();

// The URI of a protocol activation (`magnup://...`), or empty.
std::wstring ActivationUri();

}  // namespace magnup_winrt

#endif  // RUNNER_WINRT_BRIDGE_H_
