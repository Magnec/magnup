// See winrt_bridge.h. C++/WinRT from the Windows SDK; built as its own static library
// (runner/CMakeLists.txt) with exceptions on, since C++/WinRT reports errors by throwing.

#include "winrt_bridge.h"

#include <windows.h>
#include <appmodel.h>

#include <winrt/base.h>
#include <winrt/Windows.ApplicationModel.h>
#include <winrt/Windows.ApplicationModel.Activation.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Networking.PushNotifications.h>

#include <cwchar>
#include <thread>

namespace magnup_winrt {

namespace {

// The startup task's id in the MSIX manifest (pubspec.yaml → msix_config.startup_task).
constexpr wchar_t kStartupTaskId[] = L"MagnupStartup";

std::wstring HresultText(winrt::hresult hr) {
  wchar_t buf[32];
  swprintf(buf, 32, L"failed:0x%08X", static_cast<unsigned int>(static_cast<int32_t>(hr)));
  return buf;
}

std::wstring StateName(winrt::Windows::ApplicationModel::StartupTaskState s) {
  using winrt::Windows::ApplicationModel::StartupTaskState;
  switch (s) {
    case StartupTaskState::Enabled:
      return L"enabled";
    case StartupTaskState::Disabled:
      return L"disabled";
    case StartupTaskState::DisabledByUser:
      return L"disabledByUser";
    case StartupTaskState::DisabledByPolicy:
      return L"disabledByPolicy";
    case StartupTaskState::EnabledByPolicy:
      return L"enabledByPolicy";
    default:
      return L"error";
  }
}

// The activation of this launch, or null (no package identity, or a plain launch on an
// older Windows).
winrt::Windows::ApplicationModel::Activation::IActivatedEventArgs ActivatedArgs() {
  if (!HasPackageIdentity()) return nullptr;
  try {
    return winrt::Windows::ApplicationModel::AppInstance::GetActivatedEventArgs();
  } catch (...) {
    return nullptr;
  }
}

}  // namespace

bool HasPackageIdentity() {
  UINT32 length = 0;
  LONG rc = GetCurrentPackageFullName(&length, nullptr);
  return rc != APPMODEL_ERROR_NO_PACKAGE;
}

void RequestWnsChannel(std::function<void(std::wstring uri, std::wstring error)> done) {
  if (!HasPackageIdentity()) {
    done(L"", L"unpackaged");
    return;
  }
  // .get() may not block the UI (STA) thread: the request runs on its own thread.
  std::thread([done = std::move(done)]() {
    winrt::init_apartment(winrt::apartment_type::multi_threaded);
    std::wstring uri, error;
    try {
      auto channel = winrt::Windows::Networking::PushNotifications::PushNotificationChannelManager::
                         CreatePushNotificationChannelForApplicationAsync()
                             .get();
      uri = std::wstring(channel.Uri());
    } catch (winrt::hresult_error const& e) {
      error = HresultText(e.code());
    } catch (...) {
      error = L"failed";
    }
    done(uri, error);
    winrt::uninit_apartment();
  }).detach();
}

void GetStartupTaskState(std::function<void(std::wstring state)> done) {
  if (!HasPackageIdentity()) {
    done(L"unpackaged");
    return;
  }
  std::thread([done = std::move(done)]() {
    winrt::init_apartment(winrt::apartment_type::multi_threaded);
    std::wstring state = L"error";
    try {
      auto task = winrt::Windows::ApplicationModel::StartupTask::GetAsync(kStartupTaskId).get();
      state = StateName(task.State());
    } catch (...) {
      state = L"error";
    }
    done(state);
    winrt::uninit_apartment();
  }).detach();
}

void SetStartupTask(bool on, std::function<void(std::wstring state)> done) {
  if (!HasPackageIdentity()) {
    done(L"unpackaged");
    return;
  }
  std::thread([on, done = std::move(done)]() {
    winrt::init_apartment(winrt::apartment_type::multi_threaded);
    std::wstring state = L"error";
    try {
      auto task = winrt::Windows::ApplicationModel::StartupTask::GetAsync(kStartupTaskId).get();
      if (on) {
        state = StateName(task.RequestEnableAsync().get());
      } else {
        task.Disable();
        state = StateName(task.State());
      }
    } catch (...) {
      state = L"error";
    }
    done(state);
    winrt::uninit_apartment();
  }).detach();
}

bool LaunchedByStartupTask() {
  auto args = ActivatedArgs();
  return args && args.Kind() == winrt::Windows::ApplicationModel::Activation::ActivationKind::StartupTask;
}

std::wstring ActivationUri() {
  auto args = ActivatedArgs();
  if (!args || args.Kind() != winrt::Windows::ApplicationModel::Activation::ActivationKind::Protocol) return L"";
  try {
    auto p = args.as<winrt::Windows::ApplicationModel::Activation::ProtocolActivatedEventArgs>();
    return std::wstring(p.Uri().AbsoluteUri());
  } catch (...) {
    return L"";
  }
}

}  // namespace magnup_winrt
