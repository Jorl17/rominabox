#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>
#include <stdio.h>
#include "content_dialog.h"
#include "card_layout.h"
#include "../launch.h"

typedef struct {
    DLGTEMPLATE dialog;
    WORD menu, window_class, title, size;
    wchar_t face[16];
} Layout;

static void control(HWND window, const wchar_t *kind, const wchar_t *text, int id,
                    DWORD style, int x, int y, int width, int height) {
    RECT bounds = {x, y, x + width, y + height};
    HWND child;
    MapDialogRect(window, &bounds);
    child = CreateWindowExW(0, kind, text, WS_CHILD | WS_VISIBLE | style, bounds.left, bounds.top,
                            bounds.right - bounds.left, bounds.bottom - bounds.top, window,
                            (HMENU)(INT_PTR)id, GetModuleHandleW(NULL), NULL);
    SendMessageW(child, WM_SETFONT, SendMessageW(window, WM_GETFONT, 0, 0), 0);
}

static INT_PTR CALLBACK install_dialog(HWND window, UINT message, WPARAM w, LPARAM l) {
    if (message == WM_INITDIALOG) {
        CardLayout bounds = card_layout(80);
        SetWindowTextW(window, L"Install game files?");
        control(window, L"STATIC", (const wchar_t *)l, -1, SS_LEFT | SS_NOPREFIX, 12, bounds.text, 281, 80);
        control(window, L"BUTTON", L"Yes, install", IDYES, WS_TABSTOP | BS_DEFPUSHBUTTON, 70, bounds.actions, 80, 18);
        control(window, L"BUTTON", L"No, keep data folder here", IDNO, WS_TABSTOP | BS_PUSHBUTTON, 156, bounds.actions, 137, 18);
        SendMessageW(window, DM_SETDEFID, IDYES, 0);
        return TRUE;
    }
    if (message == WM_CLOSE || (message == WM_COMMAND &&
            (LOWORD(w) == IDYES || LOWORD(w) == IDNO || LOWORD(w) == IDCANCEL))) {
        EndDialog(window, message == WM_CLOSE ? IDCANCEL : LOWORD(w));
        return TRUE;
    }
    return FALSE;
}

int content_ask(uint64_t bytes) {
    static const wchar_t *units[] = {L"bytes", L"KB", L"MB", L"GB", L"TB"};
    Layout layout = {0};
    wchar_t text[512], size[64];
    double amount = (double)bytes;
    unsigned unit = 0;
    if (!rominabox_launch_tells_person())
        return IDCANCEL;
    while (amount >= 1000 && unit < 4) {
        amount /= 1000;
        unit++;
    }
    swprintf(size, 64, unit ? L"%.1f %ls" : L"%.0f %ls", amount, units[unit]);
    swprintf(text, 512, L"You can move the supporting game files (%ls) in the Data folder to a fixed location in this computer.\n"
             L"That way you can keep just the executable, without carrying the Data folder around.\n\n"
             L"Do you wish to do this? You won't see this question again after answering", size);
    layout.dialog.style = WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME | DS_CENTER | DS_SETFONT;
    layout.dialog.cx = 305;
    layout.dialog.cy = card_layout(80).bottom;
    layout.size = 9;
    wcscpy(layout.face, L"Segoe UI");
    return (int)DialogBoxIndirectParamW(GetModuleHandleW(NULL), &layout.dialog, NULL, install_dialog, (LPARAM)text);
}

static HWND progress;
static int cancelled;

static INT_PTR CALLBACK progress_dialog(HWND window, UINT message, WPARAM w, LPARAM l) {
    if (message == WM_INITDIALOG) {
        SetWindowTextW(window, l ? L"Installing game files" : L"Making the game portable");
        control(window, PROGRESS_CLASSW, L"", 100, PBS_SMOOTH, 12, 12, 216, 12);
        control(window, L"BUTTON", L"Cancel", IDCANCEL, WS_TABSTOP | BS_PUSHBUTTON, 153, 32, 75, 18);
        return TRUE;
    }
    if (message == WM_CLOSE || (message == WM_COMMAND && LOWORD(w) == IDCANCEL)) {
        cancelled = 1;
        return TRUE;
    }
    return FALSE;
}

void content_progress_start(int installing) {
    INITCOMMONCONTROLSEX init = {sizeof init, ICC_PROGRESS_CLASS};
    Layout layout = {0};
    cancelled = 0;
    if (!rominabox_launch_tells_person())
        return;
    InitCommonControlsEx(&init);
    layout.dialog.style = WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME | DS_CENTER | DS_SETFONT;
    layout.dialog.cx = 240;
    layout.dialog.cy = 62;
    layout.size = 9;
    wcscpy(layout.face, L"Segoe UI");
    progress = CreateDialogIndirectParamW(GetModuleHandleW(NULL), &layout.dialog, NULL, progress_dialog, installing);
    if (progress)
        ShowWindow(progress, SW_SHOWNORMAL);
    else
        cancelled = 1;
}

int content_progress(uint64_t done, uint64_t total) {
    if (progress) {
        MSG message;
        SendDlgItemMessageW(progress, 100, PBM_SETPOS, total ? (WPARAM)(100.0 * done / total) : 0, 0);
        while (PeekMessageW(&message, NULL, 0, 0, PM_REMOVE)) {
            if (!IsDialogMessageW(progress, &message)) {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    return !cancelled;
}

void content_progress_end(void) {
    if (progress)
        DestroyWindow(progress);
    progress = NULL;
    cancelled = 0;
}
