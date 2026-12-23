#ifndef RUNNER_PASSKEYS_WIN_H_
#define RUNNER_PASSKEYS_WIN_H_

// Passkeys and security keys on Windows (Windows Hello), on the method channel
// "magnup/passkeys" (karar 0061 D.8, docs/WINDOWS.md).
//
// The native WebAuthn API of Windows (webauthn.dll) is loaded at run time, so the app
// still starts on Windows versions without it; passkeys are then reported unavailable.
// Dart checks the relying party (only the connected server's domain or a parent of it)
// and builds the client data (origin = the server's address) before calling here; this
// file only passes the bytes to Windows and back.
//
// Methods:
//   available → int: the WebAuthn API version, 0 when there is none.
//   create {rpId, rpName, userId, userName, userDisplayName, algs, exclude, clientData,
//           timeout, attachment, uv, residentKey, attestation}
//     → {attestationObject, credentialId, transport}
//   get {rpId, allow, clientData, timeout, uv}
//     → {authenticatorData, signature, credentialId, userHandle}
// Errors carry the W3C name Windows gives (NotAllowedError when the person cancelled,
// InvalidStateError when the passkey is already there, ...) as the code and the HRESULT
// as the message; "busy" while another request is open, "unavailable" without the API.

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <flutter/method_result.h>
#include <windows.h>

#include <map>
#include <memory>
#include <optional>
#include <string>

class Passkeys {
 public:
  // Posted to the window by the worker thread: LPARAM is a `Passkeys::Reply*` this class
  // takes over.
  static constexpr UINT kReplyMessage = WM_APP + 0x34;

  struct Reply {
    int id = 0;
    flutter::EncodableMap value;
    std::string error_code;
    std::string error_message;
  };

  Passkeys(flutter::BinaryMessenger* messenger, HWND window);
  ~Passkeys();

  Passkeys(const Passkeys&) = delete;
  Passkeys& operator=(const Passkeys&) = delete;

  // Handles the worker's reply message; returns a result when handled.
  std::optional<LRESULT> HandleMessage(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);

 private:
  void HandleMethodCall(const flutter::MethodCall<flutter::EncodableValue>& call,
                        std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);

  HWND window_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
  int next_reply_ = 1;
  std::map<int, std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>> waiting_;
};

#endif  // RUNNER_PASSKEYS_WIN_H_
