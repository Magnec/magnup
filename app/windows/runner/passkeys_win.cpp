#include "passkeys_win.h"

#include <flutter/standard_method_codec.h>
#include <objbase.h>
#include <webauthn.h>

#include <cstdint>
#include <cstdio>
#include <thread>
#include <utility>
#include <vector>

#include "utils.h"

namespace {

// The functions of webauthn.dll, loaded at run time (Windows 10 1903 and later have it).
// The structure types come from <webauthn.h> in the Windows SDK; only fields of the
// structure versions named below are used, so an older webauthn.dll reads them right.
using GetApiVersionFn = DWORD(WINAPI*)();
using MakeCredentialFn = HRESULT(WINAPI*)(HWND, PCWEBAUTHN_RP_ENTITY_INFORMATION, PCWEBAUTHN_USER_ENTITY_INFORMATION,
                                          PCWEBAUTHN_COSE_CREDENTIAL_PARAMETERS, PCWEBAUTHN_CLIENT_DATA,
                                          PCWEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS,
                                          PWEBAUTHN_CREDENTIAL_ATTESTATION*);
using GetAssertionFn = HRESULT(WINAPI*)(HWND, LPCWSTR, PCWEBAUTHN_CLIENT_DATA,
                                        PCWEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS, PWEBAUTHN_ASSERTION*);
using FreeAttestationFn = void(WINAPI*)(PWEBAUTHN_CREDENTIAL_ATTESTATION);
using FreeAssertionFn = void(WINAPI*)(PWEBAUTHN_ASSERTION);
using ErrorNameFn = PCWSTR(WINAPI*)(HRESULT);

// API versions and the structure versions they bring (webauthn.h): version 1 knows the
// make-credential options up to 3 and the get-assertion options up to 4; version 3
// adds make-credential options 4 (bPreferResidentKey) and attestation 3 has
// dwUsedTransport.
constexpr DWORD kApiVersionPreferResidentKey = 3;
constexpr DWORD kMakeCredentialOptionsV3 = 3;
constexpr DWORD kMakeCredentialOptionsV4 = 4;
constexpr DWORD kGetAssertionOptionsV4 = 4;
constexpr DWORD kAttestationV3 = 3;

struct Api {
  DWORD version = 0;
  MakeCredentialFn make_credential = nullptr;
  GetAssertionFn get_assertion = nullptr;
  FreeAttestationFn free_attestation = nullptr;
  FreeAssertionFn free_assertion = nullptr;
  ErrorNameFn error_name = nullptr;
};

// Loaded once; the library stays loaded for the life of the process (a worker thread
// may still be inside it when the window closes).
const Api& LoadApi() {
  static const Api api = []() {
    Api a;
    HMODULE dll = LoadLibraryExW(L"webauthn.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (dll == nullptr) return a;
    auto get_version = reinterpret_cast<GetApiVersionFn>(GetProcAddress(dll, "WebAuthNGetApiVersionNumber"));
    a.make_credential = reinterpret_cast<MakeCredentialFn>(GetProcAddress(dll, "WebAuthNAuthenticatorMakeCredential"));
    a.get_assertion = reinterpret_cast<GetAssertionFn>(GetProcAddress(dll, "WebAuthNAuthenticatorGetAssertion"));
    a.free_attestation = reinterpret_cast<FreeAttestationFn>(GetProcAddress(dll, "WebAuthNFreeCredentialAttestation"));
    a.free_assertion = reinterpret_cast<FreeAssertionFn>(GetProcAddress(dll, "WebAuthNFreeAssertion"));
    a.error_name = reinterpret_cast<ErrorNameFn>(GetProcAddress(dll, "WebAuthNGetErrorName"));
    if (get_version == nullptr || a.make_credential == nullptr || a.get_assertion == nullptr ||
        a.free_attestation == nullptr || a.free_assertion == nullptr) {
      return Api();
    }
    a.version = get_version();
    return a;
  }();
  return api;
}

std::wstring Wide(const std::string& s) {
  if (s.empty()) return std::wstring();
  int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), nullptr, 0);
  if (n <= 0) return std::wstring();
  std::wstring out(static_cast<size_t>(n), L'\0');
  MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), &out[0], n);
  return out;
}

const flutter::EncodableValue* Field(const flutter::EncodableMap& map, const char* key) {
  auto it = map.find(flutter::EncodableValue(key));
  return it == map.end() ? nullptr : &it->second;
}

std::string Str(const flutter::EncodableMap& map, const char* key) {
  const auto* v = Field(map, key);
  if (v == nullptr) return std::string();
  if (const auto* s = std::get_if<std::string>(v)) return *s;
  return std::string();
}

int64_t Int(const flutter::EncodableValue& v, int64_t fallback) {
  if (const auto* i = std::get_if<int32_t>(&v)) return *i;
  if (const auto* l = std::get_if<int64_t>(&v)) return *l;
  return fallback;
}

int64_t Int(const flutter::EncodableMap& map, const char* key, int64_t fallback) {
  const auto* v = Field(map, key);
  return v == nullptr ? fallback : Int(*v, fallback);
}

std::vector<uint8_t> Bytes(const flutter::EncodableValue& v) {
  if (const auto* b = std::get_if<std::vector<uint8_t>>(&v)) return *b;
  return std::vector<uint8_t>();
}

std::vector<uint8_t> Bytes(const flutter::EncodableMap& map, const char* key) {
  const auto* v = Field(map, key);
  return v == nullptr ? std::vector<uint8_t>() : Bytes(*v);
}

std::vector<std::vector<uint8_t>> ByteList(const flutter::EncodableMap& map, const char* key) {
  std::vector<std::vector<uint8_t>> out;
  const auto* v = Field(map, key);
  if (v == nullptr) return out;
  if (const auto* list = std::get_if<flutter::EncodableList>(v)) {
    for (const auto& item : *list) {
      auto b = Bytes(item);
      if (!b.empty()) out.push_back(std::move(b));
    }
  }
  return out;
}

flutter::EncodableValue ToValue(const BYTE* data, DWORD size) {
  if (data == nullptr || size == 0) return flutter::EncodableValue(std::vector<uint8_t>());
  return flutter::EncodableValue(std::vector<uint8_t>(data, data + size));
}

DWORD Timeout(const flutter::EncodableMap& map) {
  int64_t t = Int(map, "timeout", 300000);
  if (t < 10000 || t > 600000) t = 300000;
  return static_cast<DWORD>(t);
}

DWORD Small(const flutter::EncodableMap& map, const char* key, DWORD max) {
  int64_t v = Int(map, key, 0);
  if (v < 0 || v > static_cast<int64_t>(max)) return 0;
  return static_cast<DWORD>(v);
}

// The credential list WebAuthn wants, pointing into `ids` (which must outlive it).
std::vector<WEBAUTHN_CREDENTIAL> Credentials(std::vector<std::vector<uint8_t>>& ids) {
  std::vector<WEBAUTHN_CREDENTIAL> out;
  for (auto& id : ids) {
    WEBAUTHN_CREDENTIAL c = {};
    c.dwVersion = WEBAUTHN_CREDENTIAL_CURRENT_VERSION;
    c.cbId = static_cast<DWORD>(id.size());
    c.pbId = id.data();
    c.pwszCredentialType = WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY;
    out.push_back(c);
  }
  return out;
}

void SetError(const Api& api, HRESULT hr, Passkeys::Reply& out) {
  PCWSTR name = api.error_name != nullptr ? api.error_name(hr) : nullptr;
  out.error_code = (name != nullptr && *name != L'\0') ? Utf8FromUtf16(name) : std::string("UnknownError");
  if (out.error_code.empty()) out.error_code = "UnknownError";
  char text[16];
  std::snprintf(text, sizeof(text), "0x%08lX", static_cast<unsigned long>(hr));
  out.error_message = text;
}

struct CreateRequest {
  std::wstring rp_id, rp_name, user_name, user_display_name;
  std::vector<uint8_t> user_id, client_data;
  std::vector<LONG> algs;
  std::vector<std::vector<uint8_t>> exclude;
  DWORD timeout = 300000, attachment = 0, uv = 0, attestation = 0;
  std::string resident_key;
};

struct GetRequest {
  std::wstring rp_id;
  std::vector<uint8_t> client_data;
  std::vector<std::vector<uint8_t>> allow;
  DWORD timeout = 300000, uv = 0;
};

void RunCreate(const Api& api, HWND hwnd, CreateRequest& r, Passkeys::Reply& out) {
  WEBAUTHN_RP_ENTITY_INFORMATION rp = {};
  rp.dwVersion = WEBAUTHN_RP_ENTITY_INFORMATION_CURRENT_VERSION;
  rp.pwszId = r.rp_id.c_str();
  rp.pwszName = r.rp_name.c_str();

  WEBAUTHN_USER_ENTITY_INFORMATION user = {};
  user.dwVersion = WEBAUTHN_USER_ENTITY_INFORMATION_CURRENT_VERSION;
  user.cbId = static_cast<DWORD>(r.user_id.size());
  user.pbId = r.user_id.data();
  user.pwszName = r.user_name.c_str();
  user.pwszDisplayName = r.user_display_name.c_str();

  std::vector<WEBAUTHN_COSE_CREDENTIAL_PARAMETER> params;
  for (LONG alg : r.algs) {
    WEBAUTHN_COSE_CREDENTIAL_PARAMETER p = {};
    p.dwVersion = WEBAUTHN_COSE_CREDENTIAL_PARAMETER_CURRENT_VERSION;
    p.pwszCredentialType = WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY;
    p.lAlg = alg;
    params.push_back(p);
  }
  WEBAUTHN_COSE_CREDENTIAL_PARAMETERS cose = {};
  cose.cCredentialParameters = static_cast<DWORD>(params.size());
  cose.pCredentialParameters = params.data();

  WEBAUTHN_CLIENT_DATA client_data = {};
  client_data.dwVersion = WEBAUTHN_CLIENT_DATA_CURRENT_VERSION;
  client_data.cbClientDataJSON = static_cast<DWORD>(r.client_data.size());
  client_data.pbClientDataJSON = r.client_data.data();
  client_data.pwszHashAlgId = WEBAUTHN_HASH_ALGORITHM_SHA_256;

  std::vector<WEBAUTHN_CREDENTIAL> exclude = Credentials(r.exclude);

  WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS options = {};
  options.dwVersion = api.version >= kApiVersionPreferResidentKey ? kMakeCredentialOptionsV4 : kMakeCredentialOptionsV3;
  options.dwTimeoutMilliseconds = r.timeout;
  options.CredentialList.cCredentials = static_cast<DWORD>(exclude.size());
  options.CredentialList.pCredentials = exclude.empty() ? nullptr : exclude.data();
  options.dwAuthenticatorAttachment = r.attachment;
  options.bRequireResidentKey = r.resident_key == "required" ? TRUE : FALSE;
  options.dwUserVerificationRequirement = r.uv;
  options.dwAttestationConveyancePreference = r.attestation;
  if (options.dwVersion >= kMakeCredentialOptionsV4) {
    options.bPreferResidentKey = r.resident_key == "preferred" ? TRUE : FALSE;
  }

  PWEBAUTHN_CREDENTIAL_ATTESTATION attestation = nullptr;
  HRESULT hr = api.make_credential(hwnd, &rp, &user, &cose, &client_data, &options, &attestation);
  if (FAILED(hr) || attestation == nullptr) {
    SetError(api, FAILED(hr) ? hr : E_FAIL, out);
    if (attestation != nullptr) api.free_attestation(attestation);
    return;
  }
  out.value[flutter::EncodableValue("attestationObject")] =
      ToValue(attestation->pbAttestationObject, attestation->cbAttestationObject);
  out.value[flutter::EncodableValue("credentialId")] = ToValue(attestation->pbCredentialId, attestation->cbCredentialId);
  int32_t transport = attestation->dwVersion >= kAttestationV3 ? static_cast<int32_t>(attestation->dwUsedTransport) : 0;
  out.value[flutter::EncodableValue("transport")] = flutter::EncodableValue(transport);
  api.free_attestation(attestation);
}

void RunGet(const Api& api, HWND hwnd, GetRequest& r, Passkeys::Reply& out) {
  WEBAUTHN_CLIENT_DATA client_data = {};
  client_data.dwVersion = WEBAUTHN_CLIENT_DATA_CURRENT_VERSION;
  client_data.cbClientDataJSON = static_cast<DWORD>(r.client_data.size());
  client_data.pbClientDataJSON = r.client_data.data();
  client_data.pwszHashAlgId = WEBAUTHN_HASH_ALGORITHM_SHA_256;

  std::vector<WEBAUTHN_CREDENTIAL> allow = Credentials(r.allow);

  WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS options = {};
  options.dwVersion = kGetAssertionOptionsV4;
  options.dwTimeoutMilliseconds = r.timeout;
  options.CredentialList.cCredentials = static_cast<DWORD>(allow.size());
  options.CredentialList.pCredentials = allow.empty() ? nullptr : allow.data();
  options.dwAuthenticatorAttachment = WEBAUTHN_AUTHENTICATOR_ATTACHMENT_ANY;
  options.dwUserVerificationRequirement = r.uv;

  PWEBAUTHN_ASSERTION assertion = nullptr;
  HRESULT hr = api.get_assertion(hwnd, r.rp_id.c_str(), &client_data, &options, &assertion);
  if (FAILED(hr) || assertion == nullptr) {
    SetError(api, FAILED(hr) ? hr : E_FAIL, out);
    if (assertion != nullptr) api.free_assertion(assertion);
    return;
  }
  out.value[flutter::EncodableValue("authenticatorData")] =
      ToValue(assertion->pbAuthenticatorData, assertion->cbAuthenticatorData);
  out.value[flutter::EncodableValue("signature")] = ToValue(assertion->pbSignature, assertion->cbSignature);
  out.value[flutter::EncodableValue("credentialId")] =
      ToValue(assertion->Credential.pbId, assertion->Credential.cbId);
  out.value[flutter::EncodableValue("userHandle")] = ToValue(assertion->pbUserId, assertion->cbUserId);
  api.free_assertion(assertion);
}

// Runs `work` on its own thread (the WebAuthn calls block until the person is done; the
// thread is a COM single-threaded apartment, as browsers use) and posts the reply to
// `hwnd`.
template <typename Work>
void RunOnWorker(HWND hwnd, int id, Work work) {
  std::thread([hwnd, id, work = std::move(work)]() mutable {
    HRESULT com = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    auto* reply = new Passkeys::Reply();
    reply->id = id;
    work(*reply);
    if (SUCCEEDED(com)) CoUninitialize();
    if (!PostMessageW(hwnd, Passkeys::kReplyMessage, 0, reinterpret_cast<LPARAM>(reply))) delete reply;
  }).detach();
}

}  // namespace

Passkeys::Passkeys(flutter::BinaryMessenger* messenger, HWND window) : window_(window) {
  channel_ = std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
      messenger, "magnup/passkeys", &flutter::StandardMethodCodec::GetInstance());
  channel_->SetMethodCallHandler([this](const auto& call, auto result) { HandleMethodCall(call, std::move(result)); });
}

Passkeys::~Passkeys() {
  if (channel_) channel_->SetMethodCallHandler(nullptr);
}

void Passkeys::HandleMethodCall(const flutter::MethodCall<flutter::EncodableValue>& call,
                                std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string& m = call.method_name();
  const Api& api = LoadApi();
  if (m == "available") {
    result->Success(flutter::EncodableValue(static_cast<int32_t>(api.version)));
    return;
  }
  if (m != "create" && m != "get") {
    result->NotImplemented();
    return;
  }
  if (api.version == 0) {
    result->Error("unavailable", "webauthn.dll");
    return;
  }
  const auto* args = call.arguments() ? std::get_if<flutter::EncodableMap>(call.arguments()) : nullptr;
  if (args == nullptr) {
    result->Error("bad_args", "arguments");
    return;
  }
  // Windows shows one passkey window at a time.
  if (!waiting_.empty()) {
    result->Error("busy", "busy");
    return;
  }
  const Api* api_ptr = &api;
  HWND hwnd = window_;
  if (m == "create") {
    CreateRequest r;
    r.rp_id = Wide(Str(*args, "rpId"));
    r.rp_name = Wide(Str(*args, "rpName"));
    r.user_id = Bytes(*args, "userId");
    r.user_name = Wide(Str(*args, "userName"));
    r.user_display_name = Wide(Str(*args, "userDisplayName"));
    r.client_data = Bytes(*args, "clientData");
    r.exclude = ByteList(*args, "exclude");
    if (const auto* algs = Field(*args, "algs")) {
      if (const auto* list = std::get_if<flutter::EncodableList>(algs)) {
        for (const auto& a : *list) {
          int64_t alg = Int(a, 0);
          if (alg != 0 && alg >= -65536 && alg <= 65535) r.algs.push_back(static_cast<LONG>(alg));
        }
      }
    }
    r.timeout = Timeout(*args);
    r.attachment = Small(*args, "attachment", WEBAUTHN_AUTHENTICATOR_ATTACHMENT_CROSS_PLATFORM);
    r.uv = Small(*args, "uv", WEBAUTHN_USER_VERIFICATION_REQUIREMENT_DISCOURAGED);
    r.attestation = Small(*args, "attestation", WEBAUTHN_ATTESTATION_CONVEYANCE_PREFERENCE_DIRECT);
    r.resident_key = Str(*args, "residentKey");
    if (r.rp_id.empty() || r.user_id.empty() || r.client_data.empty() || r.algs.empty()) {
      result->Error("bad_args", "create");
      return;
    }
    if (r.rp_name.empty()) r.rp_name = r.rp_id;
    if (r.user_display_name.empty()) r.user_display_name = r.user_name;
    int id = next_reply_++;
    waiting_[id] = std::move(result);
    RunOnWorker(hwnd, id, [api_ptr, hwnd, r = std::move(r)](Reply& out) mutable { RunCreate(*api_ptr, hwnd, r, out); });
  } else {
    GetRequest r;
    r.rp_id = Wide(Str(*args, "rpId"));
    r.client_data = Bytes(*args, "clientData");
    r.allow = ByteList(*args, "allow");
    r.timeout = Timeout(*args);
    r.uv = Small(*args, "uv", WEBAUTHN_USER_VERIFICATION_REQUIREMENT_DISCOURAGED);
    if (r.rp_id.empty() || r.client_data.empty()) {
      result->Error("bad_args", "get");
      return;
    }
    int id = next_reply_++;
    waiting_[id] = std::move(result);
    RunOnWorker(hwnd, id, [api_ptr, hwnd, r = std::move(r)](Reply& out) mutable { RunGet(*api_ptr, hwnd, r, out); });
  }
}

std::optional<LRESULT> Passkeys::HandleMessage(HWND, UINT message, WPARAM, LPARAM lparam) {
  if (message != kReplyMessage) return std::nullopt;
  std::unique_ptr<Reply> reply(reinterpret_cast<Reply*>(lparam));
  if (!reply) return 0;
  auto it = waiting_.find(reply->id);
  if (it != waiting_.end()) {
    auto result = std::move(it->second);
    waiting_.erase(it);
    if (reply->error_code.empty()) {
      result->Success(flutter::EncodableValue(std::move(reply->value)));
    } else {
      result->Error(reply->error_code, reply->error_message);
    }
  }
  return 0;
}
