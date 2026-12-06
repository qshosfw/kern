/* Zero-Flash-Overhead Modular Localization Service (/apps/lang.mod).
 *
 * Resident Zone A service (<= 1,024 B in TRANSIENT_ARENA) that streams LNG1
 * binary language packs directly from /user/lang/<cc>.lng on 2 MiB SPI NOR Flash.
 * Supports raw UTF-8 pools and FLAG_BPE 96-byte BPE-compressed packs with a
 * 4-slot RAM cache so 10 Hz marquees and scrolling perform zero flash reads.
 */
#include <krx.h>

#define IFACE_SVC_I18N    0x4931u /* "I1" */
#define KRX_OP_I18N_LOC   0x4C4Fu /* "LO" */
#define KRX_OP_I18N_RELOAD 0x4C52u /* "LR" */

#define LNG1_IDENT        0x4C4E4731u /* "LNG1" big-endian */
#define LANG_FLAG_BPE     (1u << 2)
#define BPE_DICT_BYTES    96u
#define CACHE_SLOTS       2u

typedef struct {
    const u8* key_ptr;
    u8* out_ptr;
    u16 key_len;
    u16 out_cap;
    u8 flags; /* bit 0: prefer_short */
} KrxLocReq;

typedef struct {
    const u8* path_ptr;
    u16 path_len;
} KrxPathReq;

typedef struct {
    u32 hash;
    u8 len; /* 0 = empty, 0xFF = cached miss, 1..=23 = cached UTF-8 bytes */
    u8 buf[23];
} CacheSlot;

typedef struct {
    u8 path[28];
    u8 path_len;
    u8 flags;
    u16 entry_count;
    u8 next_evict;
    u8 active;
    CacheSlot cache[CACHE_SLOTS];
} LangState;

static LangState g_st;

static u32 r32_le(const u8* p) {
    return (u32)p[0] | ((u32)p[1] << 8) | ((u32)p[2] << 16) | ((u32)p[3] << 24);
}

static u16 r16_le(const u8* p) {
    return (u16)p[0] | ((u16)p[1] << 8);
}

static void cpy(u8* dst, const u8* src, u32 n) {
    for (u32 i = 0; i < n; i++) dst[i] = src[i];
}

static u32 fnv1a_32(const u8* p, u32 n) {
    u32 h = 0x811C9DC5u;
    for (u32 i = 0; i < n; i++) {
        h ^= p[i];
        h *= 0x01000193u;
    }
    return h;
}

static u32 fs_read_at(const KrxApiTable* api, u32 off, u8* dst, u32 len) {
    return krx_fs_read_at(api, g_st.path, g_st.path_len, off, dst, (u16)len);
}

static u32 bpe_expand(const u8* dict, const u8* src, u32 slen, u8* out, u32 cap) {
    u8 stk[32];
    u32 w = 0;
    for (u32 i = 0; i < slen; i++) {
        u32 sp = 1;
        stk[0] = src[i];
        while (sp > 0) {
            u8 cur = stk[--sp];
            if (cur >= 0xD0u) {
                u32 di = ((u32)(cur - 0xD0u)) << 1;
                if (di + 1u < BPE_DICT_BYTES && sp + 2u <= 32u) {
                    stk[sp++] = dict[di + 1u];
                    stk[sp++] = dict[di];
                    continue;
                }
            }
            if (w >= cap) return 0;
            out[w++] = cur;
        }
    }
    return w;
}

static u32 lookup_hash(const KrxApiTable* api, u32 h, u8* out, u32 cap) {
    if (!g_st.active || !g_st.entry_count) return 0;
    u32 is_bpe = (g_st.flags & LANG_FLAG_BPE) != 0;
    u32 idx_base = is_bpe ? (16u + BPE_DICT_BYTES) : 16u;
    u32 lo = 0, hi = g_st.entry_count;
    u8 ent[8];
    u8 found = 0;
    while (lo < hi) {
        u32 mid = (lo + hi) >> 1;
        if (fs_read_at(api, idx_base + (mid << 3), ent, 8) != 8) return 0;
        u32 eh = r32_le(ent);
        if (eh == h) { found = 1; break; }
        if (eh < h) lo = mid + 1; else hi = mid;
    }
    if (!found || !ent[7]) return 0;
    u32 slen = ent[7];
    u32 soff = (u32)r16_le(ent + 4) | ((u32)ent[6] << 16);
    u32 pool_off = idx_base + ((u32)g_st.entry_count << 3) + soff;
    if (is_bpe) {
        if (slen > 64u) return 0;
        u8 dict[BPE_DICT_BYTES];
        u8 raw[64];
        if (fs_read_at(api, 16u, dict, BPE_DICT_BYTES) != BPE_DICT_BYTES) return 0;
        if (fs_read_at(api, pool_off, raw, slen) != slen) return 0;
        return bpe_expand(dict, raw, slen, out, cap);
    }
    if (slen > cap) return 0;
    return (fs_read_at(api, pool_off, out, slen) == slen) ? slen : 0;
}

__attribute__((section(".text.entry")))
u32 krx_entry(u32 op, const KrxApiTable* api, void* param) {
    if (!api) return 0;

    if (op == KRX_OP_START) {
        krx_call(api, OP_PROC_CTL, SUB_PROC_CTL_WAIT_MASK, 0u, 0u);
        krx_call(api, OP_PROC_CTL, SUB_PROC_CTL_SVC_REG | ((u32)IFACE_SVC_I18N << 8), 1u, 0u);
        return 1;
    }
    if (op == KRX_OP_EXIT) {
        krx_call(api, OP_PROC_CTL, SUB_PROC_CTL_SVC_REL | ((u32)IFACE_SVC_I18N << 8), 0u, 0u);
        g_st.active = 0;
        return 1;
    }
    if (!param) return 0;

    if (op == KRX_OP_I18N_RELOAD) {
        const KrxPathReq* req = (const KrxPathReq*)param;
        g_st.active = 0;
        g_st.entry_count = 0;
        for (u32 i = 0; i < CACHE_SLOTS; i++) g_st.cache[i].len = 0;
        u32 n = req->path_len < 27u ? req->path_len : 27u;
        if (!n || !req->path_ptr) return 0;
        cpy(g_st.path, req->path_ptr, n);
        g_st.path[n] = 0;
        g_st.path_len = (u8)n;
        u8 hdr[16];
        if (fs_read_at(api, 0, hdr, 16) != 16) return 0;
        u32 ident = ((u32)hdr[0] << 24) | ((u32)hdr[1] << 16) | ((u32)hdr[2] << 8) | hdr[3];
        if (ident != LNG1_IDENT || r16_le(hdr + 4) < 0x0100u) return 0;
        g_st.entry_count = r16_le(hdr + 6);
        g_st.flags = hdr[13];
        g_st.active = 1;
        return 1;
    }

    if (op == KRX_OP_I18N_LOC) {
        const KrxLocReq* r = (const KrxLocReq*)param;
        if (!r->key_ptr || !r->out_ptr || !r->key_len || !r->out_cap) return 0;
        u32 base_h = fnv1a_32(r->key_ptr, r->key_len);
        u32 primary_h = (r->flags & 1u) ? ((base_h ^ 0x1Fu) * 0x01000193u) : base_h;
        for (u32 i = 0; i < CACHE_SLOTS; i++) {
            CacheSlot* s = &g_st.cache[i];
            if (s->len && s->hash == primary_h) {
                if (s->len == 0xFFu) return 0;
                if (s->len <= r->out_cap) {
                    cpy(r->out_ptr, s->buf, s->len);
                    return s->len;
                }
            }
        }
        u32 n = lookup_hash(api, primary_h, r->out_ptr, r->out_cap);
        if (!n && (r->flags & 1u)) {
            n = lookup_hash(api, base_h, r->out_ptr, r->out_cap);
        }
        CacheSlot* slot = &g_st.cache[g_st.next_evict & (CACHE_SLOTS - 1u)];
        g_st.next_evict = (u8)((g_st.next_evict + 1u) & (CACHE_SLOTS - 1u));
        slot->hash = primary_h;
        if (!n) {
            slot->len = 0xFFu;
        } else if (n <= 23u) {
            cpy(slot->buf, r->out_ptr, n);
            slot->len = (u8)n;
        } else {
            slot->len = 0;
        }
        return n;
    }
    return 0;
}
