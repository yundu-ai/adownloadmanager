#include <ctype.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "plugin.h"

/* Look up a key in a WIT list<key-value>, returning pointer to value or NULL. */
static const plugin_string_t *find_kv(
    const adm_plugin_types_list_key_value_t *kvs,
    const char *key) {
    size_t key_len = strlen(key);
    for (size_t i = 0; i < kvs->len; ++i) {
        const plugin_string_t *k = &kvs->ptr[i].key;
        if (k->len == key_len && memcmp(k->ptr, key, key_len) == 0) {
            return &kvs->ptr[i].value;
        }
    }
    return NULL;
}

static bool is_forbidden_filename_char(unsigned char ch) {
    if (ch < 0x20 || ch == 0x7f) {
        return true;
    }
    switch (ch) {
        case '<':
        case '>':
        case ':':
        case '"':
        case '/':
        case '\\':
        case '|':
        case '?':
        case '*':
            return true;
        default:
            return false;
    }
}

/* Sanitize raw UTF-8 text into a cross-platform filename stem. */
static size_t sanitize_stem(
    const uint8_t *src,
    size_t src_len,
    char *dst,
    size_t dst_cap) {
    size_t out = 0;
    bool prev_space = true;

    for (size_t i = 0; i < src_len && out + 1 < dst_cap; ++i) {
        unsigned char ch = src[i];
        if (is_forbidden_filename_char(ch) || isspace(ch)) {
            if (!prev_space && out + 1 < dst_cap) {
                dst[out++] = ' ';
                prev_space = true;
            }
            continue;
        }
        dst[out++] = (char)ch;
        prev_space = false;
    }

    while (out > 0 && (dst[out - 1] == ' ' || dst[out - 1] == '.')) {
        --out;
    }
    dst[out] = '\0';
    return out;
}

static void log_info(const char *msg) {
    plugin_string_t s;
    plugin_string_set(&s, msg);
    adm_plugin_log_emit(ADM_PLUGIN_LOG_LEVEL_INFO, &s);
}

bool exports_adm_plugin_hooks_on_capture_enrich(
    exports_adm_plugin_hooks_capture_request_t *req,
    exports_adm_plugin_hooks_option_capture_response_t *ret,
    plugin_string_t *err) {
    (void)err;
    memset(ret, 0, sizeof(*ret));

    const plugin_string_t *author = find_kv(&req->fields, "author");
    const plugin_string_t *title = find_kv(&req->fields, "title");
    if (title == NULL && req->page_title.is_some) {
        title = &req->page_title.val;
    }
    if (title == NULL || title->len == 0) {
        ret->is_some = false;
        return true;
    }

    /* Read optional extension setting from host config (falls back to "mp4"). */
    char ext_buf[16] = "mp4";
    plugin_string_t key_ext;
    plugin_string_set(&key_ext, "default_extension");
    plugin_string_t cfg_ext;
    if (adm_plugin_config_get_string(&key_ext, &cfg_ext)) {
        if (cfg_ext.len > 0 && cfg_ext.len < sizeof(ext_buf)) {
            memcpy(ext_buf, cfg_ext.ptr, cfg_ext.len);
            ext_buf[cfg_ext.len] = '\0';
        }
        plugin_string_free(&cfg_ext);
    }

    char clean_author[96] = {0};
    char clean_title[160] = {0};
    size_t author_len = 0;
    if (author != NULL && author->len > 0) {
        author_len = sanitize_stem(author->ptr, author->len, clean_author, sizeof(clean_author));
    }
    size_t title_len = sanitize_stem(title->ptr, title->len, clean_title, sizeof(clean_title));
    if (title_len == 0) {
        ret->is_some = false;
        return true;
    }

    char filename_buf[240];
    if (author_len > 0) {
        snprintf(filename_buf, sizeof(filename_buf), "%s - %s.%s", clean_author, clean_title, ext_buf);
    } else {
        snprintf(filename_buf, sizeof(filename_buf), "%s.%s", clean_title, ext_buf);
    }

    log_info("wasm-c plugin enriched capture filename");

    ret->is_some = true;
    adm_plugin_types_capture_response_t *resp = &ret->val;
    memset(resp, 0, sizeof(*resp));

    resp->filename.is_some = true;
    plugin_string_dup(&resp->filename.val, filename_buf);

    resp->title.is_some = true;
    plugin_string_dup(&resp->title.val, clean_title);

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
