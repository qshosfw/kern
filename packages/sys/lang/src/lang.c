/* KERN Language & Fonts Manager (/apps/lang.mod, P1 Paged Module).
 *
 * Hooks into Settings -> Language via `settings.language`.
 * - Zero resident MCU Flash and zero resident SRAM overhead.
 * - Tab 0 (Languages): zero-lag cached list of Built-in English + all /user/lang/*.lng
 *   packs (built-in or custom), showing native/ASCII label, entry count, and active state.
 *   Selecting a pack updates /pref/system.cfg with CRC-32 and reloads live (no reboot).
 * - Tab 1 (Fonts): zero-lag inspector of /user/fonts/*.fnt packs (tiny5, cjk_ja, cjk_zh,
 *   or custom <cc>.fnt), showing glyph count and cell dimensions (WxH).
 */
#include <krx.h>

#define MAX_ITEMS     16u
#define VISIBLE_ROWS  4u
#define ROW_H         12
#define LIST_Y        11

#define LNG1_IDENT    0x4C4E4731u /* "LNG1" */
#define FNT1_IDENT    0x464E5431u /* "FNT1" */
#define SYS_CFG_LEN   80u
#define OFF_ACTIVE    40u
#define OFF_PATH      44u
#define OFF_CRC       76u

typedef struct {
    u8 name[24];
    u32 size;
    u8 is_dir;
    u8 reserved[3];
} KrxDirEntry;

typedef struct {
    u8 file[20];
    u8 label[18];
    u16 count;
    u8 a; /* lang: flags; font: cell_w */
    u8 b; /* lang: font_hint; font: cell_h */
} Entry;

typedef struct {
    Entry items[MAX_ITEMS];
    u8 count;
    u8 sel;
    u8 top;
    u8 tab; /* 0 = Languages, 1 = Fonts */
    u8 active_idx; /* 0 = English, 1.. = pack */
    u8 cur_active;
    u8 cur_path[32];
} State;

static State g;

static u16 r16(const u8* p) { return (u16)p[0] | ((u16)p[1] << 8); }
static u32 r32_be(const u8* p) {
    return ((u32)p[0] << 24) | ((u32)p[1] << 16) | ((u32)p[2] << 8) | p[3];
}
static u32 slen(const u8* s, u32 max) {
    u32 i = 0; while (i < max && s[i]) i++; return i;
}
static void cpy(u8* d, const u8* s, u32 n) {
    for (u32 i = 0; i < n; i++) d[i] = s[i];
}
static u8 eq_bytes(const u8* a, const u8* b, u32 n) {
    for (u32 i = 0; i < n; i++) if (a[i] != b[i]) return 0;
    return 1;
}
static u8 ends_with(const u8* s, u32 n, const char* suf) {
    if (n < 4) return 0;
    for (u32 i = 0; i < 4; i++) if (s[n - 4 + i] != (u8)suf[i]) return 0;
    return 1;
}

static u32 fmt_u16(u8* dst, u16 v) {
    u8 tmp[6]; u32 n = 0;
    do {
        u16 q = (u16)(((u32)v * 52429u) >> 19);
        u8 r = (u8)(v - q * 10u);
        tmp[n++] = (u8)('0' + r);
        v = q;
    } while (v && n < 6);
    for (u32 i = 0; i < n; i++) dst[i] = tmp[n - 1 - i];
    return n;
}

static void set_title(const KrxApiTable* api, const char* title) {
    KrxStatusBar sb;
    u8* p = (u8*)&sb;
    for (u32 i = 0; i < sizeof(sb); i++) p[i] = 0;
    sb.flags = KRX_STATUS_VISIBLE | KRX_STATUS_DIVIDER | KRX_STATUS_CUSTOM_TITLE;
    u32 n = slen((const u8*)title, 15);
    cpy((u8*)sb.title, (const u8*)title, n);
    krx_call(api, OP_UI_MODAL, SUB_UI_MODAL_SET_BAR, (u32)&sb, 0);
}

static void load_current_cfg(const KrxApiTable* api) {
    u8 cfg[SYS_CFG_LEN];
    g.cur_active = 0;
    g.cur_path[0] = 0;
    if (krx_fs_read(api, (const u8*)"/pref/system.cfg", 16, cfg, SYS_CFG_LEN) >= SYS_CFG_LEN) {
        g.cur_active = cfg[OFF_ACTIVE];
        cpy(g.cur_path, cfg + OFF_PATH, 31);
        g.cur_path[31] = 0;
    }
}

static void build_path(u8* dst, const char* dir, u32 dlen, const u8* name, u32 nlen) {
    cpy(dst, (const u8*)dir, dlen);
    dst[dlen] = '/';
    u32 take = nlen < (31u - dlen - 1u) ? nlen : (31u - dlen - 1u);
    cpy(dst + dlen + 1u, name, take);
    dst[dlen + 1u + take] = 0;
}

static void scan_tab(const KrxApiTable* api) {
    g.count = 0;
    g.sel = 0;
    g.top = 0;
    g.active_idx = 0xFF;

    if (g.tab == 0) {
        load_current_cfg(api);
        Entry* en = &g.items[g.count++];
        en->file[0] = 0;
        cpy(en->label, (const u8*)"English", 8);
        en->count = 0; en->a = 0; en->b = 0;
        if (!g.cur_active) g.active_idx = 0;
    }

    const char* dir = (g.tab == 0) ? "/user/lang" : "/user/fonts";
    u32 dlen = (g.tab == 0) ? 10u : 11u;
    const char* ext = (g.tab == 0) ? ".lng" : ".fnt";
    u32 off = 0;
    KrxDirEntry de;
    u8 full[32];
    u8 hdr[16];

    while (g.count < MAX_ITEMS) {
        KrxFsReq r;
        r.path = (const u8*)dir; r.buf = (u8*)&de; r.offset = off;
        r.len = 1; r.path_len = (u8)dlen; r.extra = 0;
        if (krx_call(api, OP_FS_READ, SUB_FS_READ_LIST_DIR, (u32)&r, 0) == 0) break;
        off++;
        if (de.is_dir) continue;
        u32 nlen = slen(de.name, 19);
        if (!ends_with(de.name, nlen, ext)) continue;

        build_path(full, dir, dlen, de.name, nlen);
        u32 flen = slen(full, 31);
        if (krx_fs_read_at(api, full, (u8)flen, 0, hdr, 16) != 16) continue;
        u32 id = r32_be(hdr);
        if (g.tab == 0 && (id != LNG1_IDENT || r16(hdr + 4) < 0x0100u)) continue;
        if (g.tab == 1 && id != FNT1_IDENT) continue;

        Entry* e = &g.items[g.count];
        cpy(e->file, de.name, nlen); e->file[nlen] = 0;
        u32 stem = nlen - 4u;
        if (stem > 17u) stem = 17u;
        cpy(e->label, de.name, stem); e->label[stem] = 0;
        if (e->label[0] >= 'a' && e->label[0] <= 'z') e->label[0] -= 32u;

        if (g.tab == 0) {
            e->count = r16(hdr + 6);
            e->a = hdr[13];
            e->b = hdr[12];
            if (g.cur_active && slen(g.cur_path, 31) == flen && eq_bytes(g.cur_path, full, flen)) {
                g.active_idx = g.count;
                g.sel = g.count;
            }
        } else {
            e->count = r16(hdr + 6);
            e->a = hdr[8];
            e->b = hdr[9];
        }
        g.count++;
    }
    if (g.sel >= VISIBLE_ROWS) g.top = g.sel - (VISIBLE_ROWS - 1u);
    set_title(api, (g.tab == 0) ? "Languages" : "Fonts");
}

static void apply_selection(const KrxApiTable* api) {
    if (g.tab != 0 || g.sel >= g.count) return;
    u8 cfg[SYS_CFG_LEN];
    if (krx_fs_read(api, (const u8*)"/pref/system.cfg", 16, cfg, SYS_CFG_LEN) < SYS_CFG_LEN) {
        krx_ui_show_toast(api, (const u8*)"Config error", 12, 1000);
        return;
    }
    if (g.sel == 0) {
        cfg[OFF_ACTIVE] = 0;
    } else {
        cfg[OFF_ACTIVE] = 1;
        for (u32 i = 0; i < 32u; i++) cfg[OFF_PATH + i] = 0;
        const Entry* e = &g.items[g.sel];
        u32 nlen = slen(e->file, 19);
        build_path(cfg + OFF_PATH, "/user/lang", 10u, e->file, nlen);
    }
    u32 crc = (u32)krx_call(api, OP_SYS_QUERY, SUB_SYS_QUERY_CRC32, (u32)cfg, OFF_CRC);
    cfg[OFF_CRC] = (u8)crc;
    cfg[OFF_CRC + 1] = (u8)(crc >> 8);
    cfg[OFF_CRC + 2] = (u8)(crc >> 16);
    cfg[OFF_CRC + 3] = (u8)(crc >> 24);
    krx_fs_write(api, (const u8*)"/pref/system.cfg", 16, cfg, SYS_CFG_LEN);
    krx_call(api, OP_SYS_PROP, 0x0100u | 0xFEu, 0, 0); /* reload config live */
    g.active_idx = g.sel;
    krx_ui_show_toast(api, g.items[g.sel].label, (u8)slen(g.items[g.sel].label, 17), 900);
}

static void render(const KrxApiTable* api) {
    krx_clear(api);
    if (g.count == 0) {
        const char* msg = (g.tab == 0) ? "No .lng packs" : "No .fnt packs";
        krx_draw_str_align(api, 64, 34, (const u8*)msg, (u8)slen((const u8*)msg, 16),
                           KRX_FONT_MUMATRIX, COLOR_FILL, KRX_ALIGN_CENTER);
    } else {
        u8 val[14];
        for (u8 i = 0; i < VISIBLE_ROWS && (g.top + i) < g.count; i++) {
            u8 idx = g.top + i;
            const Entry* e = &g.items[idx];
            u32 vn = 0;
            if (g.tab == 0) {
                if (idx == g.active_idx) {
                    cpy(val, (const u8*)"Active", 6); vn = 6;
                } else if (idx > 0) {
                    vn = fmt_u16(val, e->count);
                }
            } else {
                vn = fmt_u16(val, e->count);
                val[vn++] = ' ';
                vn += fmt_u16(val + vn, e->a);
                val[vn++] = 'x';
                vn += fmt_u16(val + vn, e->b);
            }
            KrxWidget w;
            u8* wp = (u8*)&w;
            for (u32 k = 0; k < sizeof(w); k++) wp[k] = 0;
            w.y = (i16)(LIST_Y + i * ROW_H);
            w.h = ROW_H;
            w.a = (idx == g.sel) ? 1u : 0u; /* ROW_SELECTED */
            w.b = (g.tab == 0) ? KRX_ICON_FONT : KRX_ICON_FILE_FONT;
            w.p0 = e->label;
            w.len0 = (u16)slen(e->label, 17);
            w.p1 = val;
            w.len1 = (u16)vn;
            krx_call(api, OP_UI_WIDGET, KRX_WIDGET_MENU_ITEM, (u32)&w, 0);
        }
    }
    const char* hint = (g.tab == 0) ? "[*] Fonts  [M] Apply" : "[*] Languages";
    krx_draw_str_align(api, 64, 62, (const u8*)hint, (u8)slen((const u8*)hint, 24),
                       KRX_FONT_TOMTHUMB, COLOR_FILL, KRX_ALIGN_CENTER);
}

__attribute__((section(".text.entry")))
u32 krx_entry(u32 op, const KrxApiTable* api, void* param) {
    if (!api) return 0;
    if (op == KRX_OP_START) {
        g.tab = 0;
        scan_tab(api);
        return 1;
    }
    if (op == KRX_OP_RENDER) {
        render(api);
        return 1;
    }
    if (op == KRX_OP_EVENT && param) {
        const KrxEvent* ev = (const KrxEvent*)param;
        if (ev->kind == KRX_EV_KEY && ev->payload == 0u) {
            if (ev->key == KEY_EXIT) return 0;
            if (ev->key == KEY_STAR || ev->key == KEY_4 || ev->key == KEY_6) {
                g.tab ^= 1u;
                scan_tab(api);
                return 1;
            }
            if ((ev->key == KEY_UP || ev->key == KEY_2) && g.count > 0) {
                g.sel = (g.sel == 0) ? (g.count - 1u) : (g.sel - 1u);
                if (g.sel < g.top) g.top = g.sel;
                if (g.sel >= g.top + VISIBLE_ROWS) g.top = g.sel - (VISIBLE_ROWS - 1u);
                return 1;
            }
            if ((ev->key == KEY_DOWN || ev->key == KEY_8) && g.count > 0) {
                g.sel = (g.sel + 1u >= g.count) ? 0u : (g.sel + 1u);
                if (g.sel < g.top) g.top = g.sel;
                if (g.sel >= g.top + VISIBLE_ROWS) g.top = g.sel - (VISIBLE_ROWS - 1u);
                return 1;
            }
            if (ev->key == KEY_MENU || ev->key == KEY_5) {
                apply_selection(api);
                return 1;
            }
        }
    }
    return 0;
}
