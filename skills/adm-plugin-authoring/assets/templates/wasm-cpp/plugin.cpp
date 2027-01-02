#include <algorithm>
#include <cctype>
#include <cstdint>
#include <cstring>
#include <optional>
#include <string>
#include <string_view>

extern "C" {
#include "plugin.h"
}

namespace adm {

// Lightweight non-owning view over a WIT string.
inline std::string_view as_view(const plugin_string_t &s) noexcept {
    if (s.ptr == nullptr || s.len == 0) {
        return {};
    }
    return {reinterpret_cast<const char *>(s.ptr), s.len};
}

// RAII wrapper for host-allocated WIT strings returned from imported functions.
class OwnedWitString {
  public:
    OwnedWitString() noexcept = default;
    ~OwnedWitString() { reset(); }

    OwnedWitString(const OwnedWitString &) = delete;
    OwnedWitString &operator=(const OwnedWitString &) = delete;

    plugin_string_t *raw() noexcept { return &inner_; }
    void mark_owned() noexcept { owned_ = true; }

    std::string_view view() const noexcept { return as_view(inner_); }

    void reset() noexcept {
        if (owned_) {
            plugin_string_free(&inner_);
            inner_ = {nullptr, 0};
            owned_ = false;
        }
    }

  private:
    plugin_string_t inner_{nullptr, 0};
    bool owned_{false};
};

inline void log_emit(adm_plugin_log_level_t level, std::string_view msg) {
    plugin_string_t s{
        const_cast<uint8_t *>(reinterpret_cast<const uint8_t *>(msg.data())),
        msg.size(),
    };
    adm_plugin_log_emit(level, &s);
}

inline std::optional<std::string> config_get_string(std::string_view key) {
    plugin_string_t k{
        const_cast<uint8_t *>(reinterpret_cast<const uint8_t *>(key.data())),
        key.size(),
    };
    OwnedWitString out;
    if (!adm_plugin_config_get_string(&k, out.raw())) {
        return std::nullopt;
    }
    out.mark_owned();
    return std::string(out.view());
}

inline std::optional<std::string_view> find_field(
    const adm_plugin_types_list_key_value_t &fields,
    std::string_view target) noexcept {
    for (std::size_t i = 0; i < fields.len; ++i) {
        if (as_view(fields.ptr[i].key) == target) {
            return as_view(fields.ptr[i].value);
        }
    }
    return std::nullopt;
}

inline bool is_forbidden_char(unsigned char ch) noexcept {
    if (ch < 0x20 || ch == 0x7f) {
        return true;
    }
    constexpr std::string_view kForbidden = "<>:\"/\\|?*";
    return kForbidden.find(static_cast<char>(ch)) != std::string_view::npos;
}

inline std::string sanitize_stem(std::string_view raw, std::size_t max_len = 120) {
    std::string out;
    out.reserve(std::min(raw.size(), max_len));
    bool prev_space = true;

    for (unsigned char ch : raw) {
        if (out.size() >= max_len) {
            break;
        }
        if (is_forbidden_char(ch) || std::isspace(ch) != 0) {
            if (!prev_space) {
                out.push_back(' ');
                prev_space = true;
            }
            continue;
        }
        out.push_back(static_cast<char>(ch));
        prev_space = false;
    }

    while (!out.empty() && (out.back() == ' ' || out.back() == '.')) {
        out.pop_back();
    }
    return out;
}

inline void dup_to_wit(std::string_view src, plugin_string_t &dst) {
    plugin_string_dup_n(&dst, src.data(), src.size());
}

}  // namespace adm

extern "C" {

bool exports_adm_plugin_hooks_on_capture_enrich(
    exports_adm_plugin_hooks_capture_request_t *req,
    exports_adm_plugin_hooks_option_capture_response_t *ret,
    plugin_string_t *err) {
    (void)err;
    std::memset(ret, 0, sizeof(*ret));

    auto raw_title = adm::find_field(req->fields, "title");
    if ((!raw_title.has_value() || raw_title->empty()) && req->page_title.is_some) {
        raw_title = adm::as_view(req->page_title.val);
    }
    if (!raw_title.has_value() || raw_title->empty()) {
        ret->is_some = false;
        return true;
    }

    const std::string clean_title = adm::sanitize_stem(*raw_title, 120);
    if (clean_title.empty()) {
        ret->is_some = false;
        return true;
    }

    const auto raw_author = adm::find_field(req->fields, "author");
    const std::string clean_author =
        raw_author.has_value() ? adm::sanitize_stem(*raw_author, 64) : std::string{};
    const std::string ext = adm::config_get_string("default_extension").value_or("mp4");

    std::string filename;
    if (!clean_author.empty()) {
        filename = clean_author + " - " + clean_title + "." + ext;
    } else {
        filename = clean_title + "." + ext;
    }

    adm::log_emit(ADM_PLUGIN_LOG_LEVEL_INFO, "wasm-cpp plugin enriched capture filename");

    ret->is_some = true;
    auto &resp = ret->val;
    resp.filename.is_some = true;
    adm::dup_to_wit(filename, resp.filename.val);

    resp.title.is_some = true;
    adm::dup_to_wit(clean_title, resp.title.val);

    return true;
}

bool exports_adm_plugin_hooks_on_resolve_url(
    exports_adm_plugin_hooks_resolve_url_request_t *req,
    exports_adm_plugin_hooks_option_resolve_url_response_t *ret,
    plugin_string_t *err) {
    (void)req;
    (void)err;
    ret->is_some = false;
    return true;
}

bool exports_adm_plugin_hooks_before_download(
    exports_adm_plugin_hooks_before_download_request_t *req,
    exports_adm_plugin_hooks_option_before_download_response_t *ret,
    plugin_string_t *err) {
    (void)req;
    (void)err;
    ret->is_some = false;
    return true;
}

bool exports_adm_plugin_hooks_after_download(
    exports_adm_plugin_hooks_after_download_request_t *req,
    exports_adm_plugin_hooks_option_after_download_response_t *ret,
    plugin_string_t *err) {
    (void)req;
    (void)err;
    ret->is_some = false;
    return true;
}

}  // extern "C"
