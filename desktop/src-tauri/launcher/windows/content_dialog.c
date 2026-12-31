/* Keep native button names, focus, capture and keyboard behaviour. We draw
 * their states on the same layered card as the unpacking progress. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>
#include <stdio.h>
#include "content_dialog.h"
#include "launcher_card.h"
#include "../launch.h"

typedef struct {
    UnpackDialog *dialog;
    CardState state;
    int answer;
    int keyboard;
} Prompt;

Card installation_card(uint64_t bytes, wchar_t text[512]) {
    static const wchar_t *units[] = {L"bytes", L"KB", L"MB", L"GB", L"TB"};
    wchar_t size[64];
    double amount = (double)bytes;
    unsigned unit = 0;
    while (amount >= 1000 && unit < 4) {
        amount /= 1000;
        unit++;
    }
    swprintf(size, 64, unit ? L"%.1f %ls" : L"%.0f %ls", amount, units[unit]);
    swprintf(text, 512, L"You can move the supporting game files (%ls) in the Data folder to a fixed location in this computer.\n"
             L"That way you can keep just the executable, without carrying the Data folder around.\n\n"
             L"Do you wish to do this? You won't see this question again after answering", size);
    return (Card){L"Install game files?", text, L"Yes, install", L"No, keep data folder here"};
}

Card transfer_card(int installing) {
    return (Card){installing ? L"Installing game files" : L"Making the game portable", NULL, NULL, L"Cancel"};
}

static void refresh(Prompt *p, CardState state) {
    if (state.hot != p->state.hot || state.down != p->state.down ||
        state.focus != p->state.focus || state.done != p->state.done) {
        p->state = state;
        card_draw(p->dialog, state);
    }
}

static LRESULT CALLBACK action(HWND window, UINT msg, WPARAM w, LPARAM l, UINT_PTR id, DWORD_PTR data) {
    Prompt *p = (Prompt *)data;
    CardState state = p->state;
    if (msg == WM_SETCURSOR) {
        SetCursor(LoadCursorW(NULL, (LPCWSTR)IDC_HAND));
        return TRUE;
    }
    if (msg == WM_MOUSEMOVE || msg == WM_LBUTTONDOWN) {
        POINT point = {(short)LOWORD(l), (short)HIWORD(l)};
        RECT r;
        GetClientRect(window, &r);
        if (PtInRect(&r, point)) {
            TRACKMOUSEEVENT track = {sizeof track, TME_LEAVE, window, 0};
            TrackMouseEvent(&track);
            state.hot = (int)id;
        } else
            state.hot = 0;
        if (msg == WM_LBUTTONDOWN) {
            p->keyboard = 0;
            state.focus = 0;
        }
    } else if (msg == WM_MOUSELEAVE && state.hot == (int)id)
        state.hot = 0;
    else if (msg == WM_SETFOCUS || msg == WM_KILLFOCUS)
        state.focus = msg == WM_SETFOCUS && p->keyboard ? (int)id : 0;
    else if (msg == BM_SETSTATE)
        state.down = w ? (int)id : 0;
    else if (msg == WM_CAPTURECHANGED || msg == WM_CANCELMODE)
        state.down = 0;
    refresh(p, state);
    return DefSubclassProc(window, msg, w, l);
}

static LRESULT CALLBACK events(HWND window, UINT msg, WPARAM w, LPARAM l, UINT_PTR id, DWORD_PTR data) {
    Prompt *p = (Prompt *)data;
    (void)id;
    if (msg == WM_CLOSE || (msg == WM_COMMAND && HIWORD(w) == BN_CLICKED)) {
        int answer = msg == WM_CLOSE ? IDCANCEL : LOWORD(w);
        if (answer == IDYES || answer == IDNO || answer == IDCANCEL)
            p->answer = answer;
        return 0;
    }
    if (msg == WM_DRAWITEM) {
        DRAWITEMSTRUCT *item = (DRAWITEMSTRUCT *)l;
        CardState state = p->state;
        if (item->itemState & ODS_SELECTED)
            state.down = (int)item->CtlID;
        else if (state.down == (int)item->CtlID)
            state.down = 0;
        refresh(p, state);
        return TRUE;
    }
    if (msg == WM_SETFOCUS) {
        SetFocus(GetNextDlgTabItem(window, NULL, FALSE));
        return 0;
    }
    return DefSubclassProc(window, msg, w, l);
}

static int control(Prompt *p, const wchar_t *label, int id) {
    RECT r = card_bounds(p->dialog, id);
    HWND child = CreateWindowExW(0, id ? L"BUTTON" : L"STATIC", label,
        WS_CHILD | WS_VISIBLE | (id ? WS_TABSTOP | BS_OWNERDRAW : SS_NOPREFIX),
        r.left, r.top, r.right-r.left, r.bottom-r.top, card_window(p->dialog),
        (HMENU)(INT_PTR)id, GetModuleHandleW(NULL), NULL);
    return child && (!id || SetWindowSubclass(child, action, id, (DWORD_PTR)p));
}

static int open_prompt(Prompt *p, Card card) {
    DPI_AWARENESS_CONTEXT previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    HWND window;
    p->dialog = card_open(unpack_artwork(), &card);
    if (!p->dialog)
        goto failed;
    window = card_window(p->dialog);
    if (!SetWindowSubclass(window, events, 1, (DWORD_PTR)p)
        || (card.body && !control(p, card.body, 0))
        || (card.primary && !control(p, card.primary, IDYES))
        || !control(p, card.secondary, card.primary ? IDNO : IDCANCEL))
        goto failed;
    card_draw(p->dialog, p->state);
    ShowWindow(window, SW_SHOWNORMAL);
    SetThreadDpiAwarenessContext(previous);
    return 1;
failed:
    unpack_dialog_close(p->dialog);
    p->dialog = NULL;
    SetThreadDpiAwarenessContext(previous);
    return 0;
}

static void dispatch(Prompt *p, MSG *message) {
    HWND window = card_window(p->dialog);
    if (message->message == WM_KEYDOWN && (message->hwnd == window || IsChild(window, message->hwnd))) {
        HWND child = GetFocus();
        switch (message->wParam) {
        case VK_ESCAPE:
            p->answer = IDCANCEL;
            return;
        case VK_TAB:
        case VK_LEFT:
        case VK_RIGHT: {
            int back = message->wParam == VK_LEFT || (message->wParam == VK_TAB && GetKeyState(VK_SHIFT) < 0);
            HWND next = GetNextDlgTabItem(window, child == window ? NULL : child, back);
            p->keyboard = 1;
            if (next) {
                SetFocus(next);
                CardState state = p->state;
                state.focus = GetDlgCtrlID(next);
                refresh(p, state);
            }
            return;
        }
        case VK_RETURN:
            if (child && IsChild(window, child) && !(message->lParam & (1L << 30)))
                SendMessageW(child, BM_CLICK, 0, 0);
            return;
        }
    }
    TranslateMessage(message);
    DispatchMessageW(message);
}

static int ask_card(Card card) {
    Prompt p = {0};
    MSG message;
    if (!rominabox_launch_tells_person())
        return IDCANCEL;
    if (!open_prompt(&p, card))
        return -1;
    while (!p.answer && GetMessageW(&message, NULL, 0, 0) > 0)
        dispatch(&p, &message);
    unpack_dialog_close(p.dialog);
    return p.answer ? p.answer : IDCANCEL;
}

int content_ask(uint64_t bytes) {
    wchar_t text[512];
    return ask_card(installation_card(bytes, text));
}

int quality_ask(void) {
    return ask_card((Card){L"The game failed to start",
                    L"Would you like to try again with the lowest graphics settings?",
                    L"Retry", L"Cancel"}) == IDYES;
}

static Prompt progress;

void content_progress_start(int installing) {
    progress = (Prompt){0};
    if (rominabox_launch_tells_person() && !open_prompt(&progress, transfer_card(installing)))
        progress.answer = IDCANCEL;
}

int content_progress(uint64_t done, uint64_t total) {
    if (progress.dialog) {
        MSG message;
        CardState state = progress.state;
        state.done = total ? (double)done / total : 0;
        if (card_progress_changed(progress.dialog, state.done))
            refresh(&progress, state);
        while (!progress.answer && PeekMessageW(&message, NULL, 0, 0, PM_REMOVE))
            dispatch(&progress, &message);
    }
    return !progress.answer;
}

void content_progress_end(void) {
    unpack_dialog_close(progress.dialog);
    progress = (Prompt){0};
}
