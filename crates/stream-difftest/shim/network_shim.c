// What the tests of stream/network.c and stream/cookies.c need around the
// functions libmpv.a exports: an mpv_global with real option storage, a
// stream that points to it, and the option defaults of mp_network_conf.

#include <string.h>

#include "common/common.h"
#include "common/global.h"
#include "common/msg.h"
#include "common/tags.h"
#include "mpv_talloc.h"
#include "options/m_config.h"
#include "options/m_config_frontend.h"
#include "options/options.h"
#include "stream/network.h"
#include "stream/stream.h"

struct dt_net_env {
    struct mpv_global *global;
    struct m_config *config;
    struct stream stream;
};

// A global whose options are mpv's defaults, with --metadata-codepage set to
// meta_cp. NULL if mpv refuses the option value.
struct dt_net_env *dt_net_env_new(const char *meta_cp)
{
    struct dt_net_env *e = talloc_zero(NULL, struct dt_net_env);
    e->global = talloc_zero(e, struct mpv_global);
    e->global->log = mp_null_log;
    e->config = m_config_new(e, mp_null_log, &mp_opt_root);
    e->global->config = e->config->shadow;
    if (m_config_set_option_cli(e->config, bstr0("metadata-codepage"),
                                bstr0(meta_cp), 0) < 0)
    {
        talloc_free(e);
        return NULL;
    }
    e->stream.global = e->global;
    e->stream.log = mp_null_log;
    return e;
}

struct stream *dt_net_env_stream(struct dt_net_env *e) { return &e->stream; }
struct mpv_global *dt_net_env_global(struct dt_net_env *e) { return e->global; }
struct mp_log *dt_net_env_log(struct dt_net_env *e) { return e->global->log; }

struct dt_network_opts {
    int cookies_enabled;
    const char *cookies_file;
    const char *useragent;
    const char *referrer;
    char **http_header_fields;
    int tls_verify;
    const char *tls_ca_file;
    const char *tls_cert_file;
    const char *tls_key_file;
    double timeout;
    const char *http_proxy;
};

void dt_network_defaults(struct dt_network_opts *out)
{
    const struct mp_network_opts *d = mp_network_conf.defaults;
    *out = (struct dt_network_opts){
        .cookies_enabled = d->cookies_enabled,
        .cookies_file = d->cookies_file,
        .useragent = d->useragent,
        .referrer = d->referrer,
        .http_header_fields = d->http_header_fields,
        .tls_verify = d->tls_verify,
        .tls_ca_file = d->tls_ca_file,
        .tls_cert_file = d->tls_cert_file,
        .tls_key_file = d->tls_key_file,
        .timeout = d->timeout,
        .http_proxy = d->http_proxy,
    };
}

int dt_tags_num(const struct mp_tags *t) { return t->num_keys; }
const char *dt_tags_key(const struct mp_tags *t, int n) { return t->keys[n]; }
const char *dt_tags_value(const struct mp_tags *t, int n) { return t->values[n]; }
