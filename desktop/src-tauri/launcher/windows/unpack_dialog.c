/* The unpacking dialog on first launch (unpack_dialog.h). The card looks
 * like the builder's pop-up, with white paper, a 3-pixel ink border and a
 * hard 5-pixel ink shadow. The logo is the builder's drop-zone logo, turned 7
 * degrees with its own hard shadow. We use a layered window, so the card's
 * shadow falls on whatever is behind it. */
#define COBJMACROS
#include "launcher_card.h"
#include "card_layout.h"

#include <windows.h>
#include <gdiplus.h>
#include <shellscalingapi.h>
#include <shlwapi.h>
#include <stdlib.h>
#include <string.h>

/* The default palette from desktop/designs.json, as in the builder. */
#define INK RIB_BRAND_BACKGROUND
#define PAPER 0xffffffffu
#define BAR RIB_BRAND_SCREEN

/* The card in pixels at 96 dots per inch. */
enum {
    CARD_WIDTH = 320,
    CARD_HEIGHT = 92,
    BORDER = 3,
    SHADOW = 5,
    LOGO = 54,
    LOGO_LEFT = 18,
    LOGO_SHADOW = 4,
    TEXT_LEFT = 90,
    TEXT_RIGHT = 22,
    TITLE_TOP = 22,
    TITLE_HEIGHT = 22,
    BAR_TOP = 52,
    BAR_HEIGHT = 12,
    BAR_BORDER = 2,
};
#define TILT (-7.0f)
#define TITLE_SIZE 15.0f

typedef struct {
    ULONG_PTR gdiplus;
    GpBitmap *logo;
    GpFontCollection *fonts;
    GpFontFamily *family;
} Look;

struct UnpackDialog {
    Look look;
    Card card;
    RECT body, primary, secondary;
    int paper_width;
    HWND window;
    HDC canvas_dc;
    HBITMAP canvas_bitmap;
    void *canvas_bits;
    int width;
    int height;
    float scale;
    int bar_drawn;
};

static const wchar_t window_class[] = L"RomInABoxUnpack";

static void forget(Look *look) {
    if (look->logo)
        GdipDisposeImage((GpImage *)look->logo);
    if (look->fonts)
        GdipDeletePrivateFontCollection(&look->fonts);
    if (look->gdiplus)
        GdiplusShutdown(look->gdiplus);
    memset(look, 0, sizeof *look);
}

static int prepare(const UnpackLook *given, Look *look) {
    GdiplusStartupInput input = {1, NULL, FALSE, FALSE};
    IStream *stream;
    INT found = 0;
    memset(look, 0, sizeof *look);
    if (GdiplusStartup(&look->gdiplus, &input, NULL) != Ok)
        return -1;
    stream = SHCreateMemStream(given->logo_png, (UINT)given->logo_size);
    if (!stream || GdipCreateBitmapFromStream(stream, &look->logo) != Ok) {
        if (stream)
            IStream_Release(stream);
        forget(look);
        return -1;
    }
    IStream_Release(stream);
    if (GdipNewPrivateFontCollection(&look->fonts) != Ok
        || GdipPrivateAddMemoryFont(look->fonts, given->font_ttf, (INT)given->font_size) != Ok
        || GdipGetFontCollectionFamilyList(look->fonts, 1, &look->family, &found) != Ok || found != 1) {
        forget(look);
        return -1;
    }
    return 0;
}

static void fill(GpGraphics *graphics, ARGB colour, float x, float y, float width, float height) {
    GpSolidFill *brush;
    GdipCreateSolidFill(colour, &brush);
    GdipFillRectangle(graphics, (GpBrush *)brush, x, y, width, height);
    GdipDeleteBrush((GpBrush *)brush);
}

/* Draw the logo turned about its centre, with `attributes` (the shadow's
 * colour) or as it is. */
static void logo(GpGraphics *graphics, const Look *look, float x, float y, float size, GpImageAttributes *attributes) {
    UINT width = 0;
    UINT height = 0;
    GdipGetImageWidth((GpImage *)look->logo, &width);
    GdipGetImageHeight((GpImage *)look->logo, &height);
    GdipResetWorldTransform(graphics);
    GdipTranslateWorldTransform(graphics, x + size / 2, y + size / 2, MatrixOrderPrepend);
    GdipRotateWorldTransform(graphics, TILT, MatrixOrderPrepend);
    GdipDrawImageRectRect(graphics, (GpImage *)look->logo, -size / 2, -size / 2, size, size, 0, 0, (REAL)width,
                          (REAL)height, UnitPixel, attributes, NULL, NULL);
    GdipResetWorldTransform(graphics);
}

static GpFont *lettering(const Look *look, float pixels) {
    GpFont *font = NULL;
    if (GdipCreateFont(look->family, pixels, FontStyleBold, UnitPixel, &font) != Ok)
        GdipCreateFont(look->family, pixels, FontStyleRegular, UnitPixel, &font);
    return font;
}

/* Measure with the same private font and width that we use for painting.
 * Keep explicit paragraph breaks, and let GDI+ wrap within each paragraph. */
static float words(GpGraphics *g, const Look *look, const wchar_t *text, RectF box,
                   float pixels, ARGB colour, int centred, int measuring) {
    GpFont *font = lettering(look, pixels);
    GpStringFormat *format;
    RectF measured = {0};
    GpSolidFill *ink;
    if (!font)
        return 0;
    GdipCreateStringFormat(centred ? StringFormatFlagsNoWrap : 0, LANG_NEUTRAL, &format);
    if (centred) {
        GdipSetStringFormatAlign(format, StringAlignmentCenter);
        GdipSetStringFormatLineAlign(format, StringAlignmentCenter);
    }
    if (measuring)
        GdipMeasureString(g, text, -1, font, &box, format, &measured, NULL, NULL);
    else {
        GdipCreateSolidFill(colour, &ink);
        GdipDrawString(g, text, -1, font, &box, format, (GpBrush *)ink);
        GdipDeleteBrush((GpBrush *)ink);
    }
    GdipDeleteStringFormat(format);
    GdipDeleteFont(font);
    return measured.Height;
}

static int px(float value) {
    return (int)(value + 0.5f);
}

static RECT scaled(float s, int x, int y, int width, int height) {
    return (RECT){px(x*s), px(y*s), px((x+width)*s), px((y+height)*s)};
}

static RectF box(RECT r) {
    return (RectF){(REAL)r.left, (REAL)r.top, (REAL)(r.right-r.left), (REAL)(r.bottom-r.top)};
}

static int measure(UnpackDialog *d, float s) {
    int width = CARD_WIDTH, height = CARD_HEIGHT;
    d->scale = s;
    if (d->card.body) {
        GpBitmap *bitmap;
        GpGraphics *g;
        float text = 0;
        CardLayout layout;
        width = 570;
        if (GdipCreateBitmapFromScan0(1, 1, 0, PixelFormat32bppPARGB, NULL, &bitmap) != Ok)
            return 0;
        if (GdipGetImageGraphicsContext((GpImage *)bitmap, &g) == Ok) {
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
            text = words(g, &d->look, d->card.body, box(scaled(s, 28, 0, width - 56, 2000)),
                         15*s, INK, 0, 1);
            GdipDeleteGraphics(g);
        }
        GdipDisposeImage((GpImage *)bitmap);
        if (text <= 0)
            return 0;
        layout = card_layout((int)(text/s) + 2);
        height = layout.bottom;
        d->body = scaled(s, 28, layout.text, width-56, layout.actions-18-layout.text);
        d->primary = scaled(s, width-28-232-12-142, layout.actions, 142, 46);
        d->secondary = scaled(s, width-28-232, layout.actions, 232, 46);
    } else if (d->card.secondary) {
        width = 414;
        height = 146;
        d->secondary = scaled(s, width-22-108, 84, 108, 40);
    }
    d->paper_width = width;
    d->width = px((width + SHADOW)*s);
    d->height = px((height + SHADOW)*s);
    return 1;
}

static void button(GpGraphics *g, const Look *look, float s, RECT bounds, const wchar_t *label,
                   int id, CardState state) {
    RectF r = box(bounds);
    int primary = id == IDYES;
    int hot = state.hot == id;
    int down = state.down == id;
    float shift = down ? s : hot ? -s : 0;
    float shadow = (primary ? 4 : 3)*s;
    r.X += shift;
    r.Y += shift;
    if (state.focus == id) {
        fill(g, BAR, r.X-7*s, r.Y-7*s, r.Width+14*s, r.Height+14*s);
        fill(g, PAPER, r.X-4*s, r.Y-4*s, r.Width+8*s, r.Height+8*s);
    }
    if (hot && !down)
        fill(g, INK, r.X+shadow, r.Y+shadow, r.Width, r.Height);
    if (primary)
        fill(g, hot || down ? RIB_BRAND_FOCUS : BAR, r.X, r.Y, r.Width, r.Height);
    else {
        fill(g, INK, r.X, r.Y, r.Width, r.Height);
        fill(g, PAPER, r.X+s, r.Y+s, r.Width-2*s, r.Height-2*s);
    }
    words(g, look, label, r, (primary ? 15 : 13)*s, primary ? PAPER : INK, 1, 0);
}

static void draw(GpGraphics *graphics, const UnpackDialog *d, CardState state) {
    const Look *look = &d->look;
    const wchar_t *title = d->card.title;
    double done = state.done;
    float scale = d->scale;
    const float card_width = d->paper_width * scale;
    const float card_height = d->height - SHADOW * scale;
    const float border = BORDER * scale;
    const float text_left = TEXT_LEFT * scale;
    const float text_width = (d->paper_width - TEXT_LEFT - TEXT_RIGHT) * scale;
    const float bar_top = BAR_TOP * scale;
    const float bar_height = BAR_HEIGHT * scale;
    const float bar_border = BAR_BORDER * scale;
    const float logo_size = LOGO * scale;
    const float logo_top = (d->card.body ? 16 : (CARD_HEIGHT - LOGO) / 2) * scale;
    ColorMatrix silhouette = {{{0}}};
    GpImageAttributes *shadow;
    GpFont *font = NULL;
    GpStringFormat *format;
    GpSolidFill *ink;
    RectF line = {text_left, TITLE_TOP * scale, text_width, TITLE_HEIGHT * scale};
    float filled;

    GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);
    GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
    GdipSetCompositingQuality(graphics, CompositingQualityHighQuality);
    GdipSetTextRenderingHint(graphics, TextRenderingHintAntiAliasGridFit);
    GdipGraphicsClear(graphics, 0);

    /* The card and its shadow. */
    fill(graphics, INK, SHADOW * scale, SHADOW * scale, card_width, card_height);
    fill(graphics, INK, 0, 0, card_width, card_height);
    fill(graphics, PAPER, border, border, card_width - 2 * border, card_height - 2 * border);

    /* The logo's shadow is the logo in ink, where it is opaque. */
    silhouette.m[3][3] = 1;
    silhouette.m[4][0] = ((INK >> 16) & 255) / 255.0f;
    silhouette.m[4][1] = ((INK >> 8) & 255) / 255.0f;
    silhouette.m[4][2] = (INK & 255) / 255.0f;
    silhouette.m[4][4] = 1;
    GdipCreateImageAttributes(&shadow);
    GdipSetImageAttributesColorMatrix(shadow, ColorAdjustTypeDefault, TRUE, &silhouette, NULL, ColorMatrixFlagsDefault);
    logo(graphics, look, LOGO_LEFT * scale + LOGO_SHADOW * scale, logo_top + LOGO_SHADOW * scale, logo_size, shadow);
    GdipDisposeImageAttributes(shadow);
    logo(graphics, look, LOGO_LEFT * scale, logo_top, logo_size, NULL);

    if (d->card.body) {
        words(graphics, look, title, (RectF){text_left, 27*scale, text_width, 42*scale},
              21*scale, INK, 0, 0);
        words(graphics, look, d->card.body, box(d->body), 15*scale, INK, 0, 0);
        button(graphics, look, scale, d->primary, d->card.primary, IDYES, state);
        button(graphics, look, scale, d->secondary, d->card.secondary, IDNO, state);
        return;
    }
    if (d->card.secondary)
        button(graphics, look, scale, d->secondary, d->card.secondary, IDCANCEL, state);

    /* The title, on one line, cut with an ellipsis when it is long. */
    if (GdipCreateFont(look->family, TITLE_SIZE * scale, FontStyleBold, UnitPixel, &font) != Ok)
        GdipCreateFont(look->family, TITLE_SIZE * scale, FontStyleRegular, UnitPixel, &font);
    GdipCreateStringFormat(StringFormatFlagsNoWrap, LANG_NEUTRAL, &format);
    GdipSetStringFormatTrimming(format, StringTrimmingEllipsisCharacter);
    GdipSetStringFormatLineAlign(format, StringAlignmentCenter);
    GdipCreateSolidFill(INK, &ink);
    if (font)
        GdipDrawString(graphics, title, -1, font, &line, format, (GpBrush *)ink);
    GdipDeleteBrush((GpBrush *)ink);
    GdipDeleteStringFormat(format);
    if (font)
        GdipDeleteFont(font);

    /* The bar: an ink outline, paper inside, filled with the screen colour. */
    fill(graphics, INK, text_left, bar_top, text_width, bar_height);
    fill(graphics, PAPER, text_left + bar_border, bar_top + bar_border, text_width - 2 * bar_border,
         bar_height - 2 * bar_border);
    if (done < 0)
        done = 0;
    if (done > 1)
        done = 1;
    filled = (float)((text_width - 2 * bar_border) * done);
    if (filled > 0)
        fill(graphics, BAR, text_left + bar_border, bar_top + bar_border, filled, bar_height - 2 * bar_border);
}

static int bar_pixels(const UnpackDialog *dialog, double done) {
    return (int)((dialog->paper_width - TEXT_LEFT - TEXT_RIGHT - 2 * BAR_BORDER) * dialog->scale * done);
}

int card_progress_changed(const UnpackDialog *dialog, double done) {
    return bar_pixels(dialog, done) != dialog->bar_drawn;
}

void card_draw(UnpackDialog *dialog, CardState state) {
    GpBitmap *canvas;
    GpGraphics *graphics;
    POINT origin = {0, 0};
    SIZE size = {dialog->width, dialog->height};
    BLENDFUNCTION blend = {AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
    if (GdipCreateBitmapFromScan0(dialog->width, dialog->height, dialog->width * 4, PixelFormat32bppPARGB,
                                  dialog->canvas_bits, &canvas) != Ok)
        return;
    if (GdipGetImageGraphicsContext((GpImage *)canvas, &graphics) == Ok) {
        draw(graphics, dialog, state);
        GdipFlush(graphics, FlushIntentionSync);
        GdipDeleteGraphics(graphics);
    }
    GdipDisposeImage((GpImage *)canvas);
    UpdateLayeredWindow(dialog->window, NULL, NULL, &size, dialog->canvas_dc, &origin, 0, &blend, ULW_ALPHA);
    dialog->bar_drawn = bar_pixels(dialog, state.done);
}

static void answer(void) {
    MSG message;
    while (PeekMessageW(&message, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}

HWND card_window(UnpackDialog *dialog) { return dialog->window; }

RECT card_bounds(UnpackDialog *dialog, int id) {
    if (id == IDYES)
        return dialog->primary;
    if (id == IDNO || id == IDCANCEL)
        return dialog->secondary;
    return dialog->body;
}

UnpackDialog *card_open(const UnpackLook *look, const Card *card) {
    WNDCLASSW description = {0};
    UnpackDialog *dialog = calloc(1, sizeof *dialog);
    POINT pointer = {0, 0};
    HMONITOR monitor;
    MONITORINFO area = {0};
    UINT dpi_x = 96;
    UINT dpi_y = 96;
    BITMAPINFO format = {0};
    HDC screen;
    DPI_AWARENESS_CONTEXT previous;
    if (!dialog || prepare(look, &dialog->look) != 0) {
        free(dialog);
        return NULL;
    }
    dialog->card = *card;
    dialog->card.title = _wcsdup(card->title ? card->title : L"");

    area.cbSize = sizeof area;
    format.bmiHeader.biSize = sizeof format.bmiHeader;
    /* We draw at the screen's own scale, and Windows does not stretch the
     * window, because only this window is DPI aware. */
    previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    GetCursorPos(&pointer);
    monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTOPRIMARY);
    if (!GetMonitorInfoW(monitor, &area))
        goto failed;
    if (GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &dpi_x, &dpi_y) != S_OK)
        dpi_x = 96;
    dialog->scale = dpi_x / 96.0f;
    if (!dialog->card.title || !measure(dialog, dialog->scale))
        goto failed;
    if (dialog->width > area.rcWork.right - area.rcWork.left || dialog->height > area.rcWork.bottom - area.rcWork.top) {
        float fit_x = (area.rcWork.right - area.rcWork.left) / (float)dialog->width;
        float fit_y = (area.rcWork.bottom - area.rcWork.top) / (float)dialog->height;
        if (!measure(dialog, dialog->scale * min(fit_x, fit_y) * 0.95f))
            goto failed;
    }

    format.bmiHeader.biWidth = dialog->width;
    format.bmiHeader.biHeight = -dialog->height;
    format.bmiHeader.biPlanes = 1;
    format.bmiHeader.biBitCount = 32;
    format.bmiHeader.biCompression = BI_RGB;
    screen = GetDC(NULL);
    dialog->canvas_dc = CreateCompatibleDC(screen);
    ReleaseDC(NULL, screen);
    dialog->canvas_bitmap = CreateDIBSection(dialog->canvas_dc, &format, DIB_RGB_COLORS, &dialog->canvas_bits, NULL, 0);
    if (!dialog->canvas_bitmap)
        goto failed;
    SelectObject(dialog->canvas_dc, dialog->canvas_bitmap);

    description.lpfnWndProc = DefWindowProcW;
    description.hInstance = GetModuleHandleW(NULL);
    description.lpszClassName = card->secondary ? L"RomInABoxQuestion" : window_class;
    description.hCursor = LoadCursorW(NULL, card->secondary ? (LPCWSTR)IDC_ARROW : (LPCWSTR)IDC_APPSTARTING);
    RegisterClassW(&description);
    dialog->window = CreateWindowExW(WS_EX_LAYERED | (card->secondary ? WS_EX_APPWINDOW : WS_EX_TOOLWINDOW),
                                     description.lpszClassName, dialog->card.title, WS_POPUP,
                                     (area.rcWork.left + area.rcWork.right - dialog->width) / 2,
                                     (area.rcWork.top + area.rcWork.bottom - dialog->height) / 2, dialog->width,
                                     dialog->height, NULL, NULL, GetModuleHandleW(NULL), NULL);
    if (!dialog->window)
        goto failed;
    SetThreadDpiAwarenessContext(previous);
    return dialog;

failed:
    SetThreadDpiAwarenessContext(previous);
    unpack_dialog_close(dialog);
    return NULL;
}

UnpackDialog *unpack_dialog_open(const UnpackLook *look) {
    Card card = {.title = look->title};
    UnpackDialog *dialog = card_open(look, &card);
    if (!dialog)
        return NULL;
    card_draw(dialog, (CardState){0});
    ShowWindow(dialog->window, SW_SHOWNOACTIVATE);
    answer();
    return dialog;
}

void unpack_dialog_progress(UnpackDialog *dialog, double done) {
    if (!dialog)
        return;
    if (card_progress_changed(dialog, done))
        card_draw(dialog, (CardState){.done = done});
    answer();
}

void unpack_dialog_close(UnpackDialog *dialog) {
    if (!dialog)
        return;
    if (dialog->window)
        DestroyWindow(dialog->window);
    if (dialog->canvas_dc)
        DeleteDC(dialog->canvas_dc);
    if (dialog->canvas_bitmap)
        DeleteObject(dialog->canvas_bitmap);
    forget(&dialog->look);
    free((void *)dialog->card.title);
    free(dialog);
}

int unpack_dialog_picture(const UnpackLook *given, double done, unsigned dpi, const wchar_t *png) {
    Card card = {.title = given->title};
    return card_picture(given, &card, (CardState){.done = done}, dpi, png);
}

int card_picture(const UnpackLook *given, const Card *card, CardState state, unsigned dpi, const wchar_t *png) {
    /* image/png's encoder. */
    static const CLSID png_encoder = {0x557cf406, 0x1a04, 0x11d3, {0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e}};
    UnpackDialog d = {.card = *card};
    GpBitmap *canvas;
    GpGraphics *graphics;
    float scale = dpi / 96.0f;
    int written = -1;
    if (prepare(given, &d.look) != 0)
        return -1;
    if (measure(&d, scale) && GdipCreateBitmapFromScan0(d.width, d.height, 0, PixelFormat32bppPARGB, NULL, &canvas) == Ok) {
        if (GdipGetImageGraphicsContext((GpImage *)canvas, &graphics) == Ok) {
            draw(graphics, &d, state);
            GdipDeleteGraphics(graphics);
            written = GdipSaveImageToFile((GpImage *)canvas, png, &png_encoder, NULL) == Ok ? 0 : -1;
        }
        GdipDisposeImage((GpImage *)canvas);
    }
    forget(&d.look);
    return written;
}
