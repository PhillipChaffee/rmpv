// The static function of common/common.c.
#include "common/common.c"

bool dt_mp_parse_escape(void *talloc_ctx, bstr *dst, bstr *code)
{
    return mp_parse_escape(talloc_ctx, dst, code);
}
