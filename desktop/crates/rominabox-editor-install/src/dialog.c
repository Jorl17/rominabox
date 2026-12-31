#define WIN32_LEAN_AND_MEAN
#define UNICODE
#define _UNICODE
#include <windows.h>
#include <commctrl.h>

int builder_path(wchar_t *path, DWORD count) {
    DWORD size = count * sizeof(wchar_t);
    if (RegGetValueW(HKEY_CURRENT_USER, L"Software\\ROM-in-a-Box", L"SettingsEditor1",
        RRF_RT_REG_SZ, NULL, path, &size) == ERROR_SUCCESS && GetFileAttributesW(path) != INVALID_FILE_ATTRIBUTES)
        return 1;
    return RegGetValueW(HKEY_CURRENT_USER,
        L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\ROM-in-a-Box", L"DisplayVersion",
        RRF_RT_REG_SZ, NULL, NULL, NULL) == ERROR_SUCCESS ? 2 : 0;
}

static int answer;
static HWND window, heading, text, accept, cancel, bar;
static HFONT font, bold;
static int dpi;

static LRESULT CALLBACK events(HWND hwnd, UINT msg, WPARAM w, LPARAM l) {
    if (msg == WM_CLOSE || (msg == WM_COMMAND && LOWORD(w) == IDCANCEL)) {
        if (IsWindowEnabled(cancel)) answer = -1;
        return 0;
    }
    if (msg == WM_COMMAND && LOWORD(w) == IDOK && IsWindowVisible(accept)) {
        answer = 1;
        return 0;
    }
    if (msg == WM_CTLCOLORSTATIC) {
        SetBkMode((HDC)w, TRANSPARENT);
        return (LRESULT)GetStockObject(WHITE_BRUSH);
    }
    return DefWindowProcW(hwnd, msg, w, l);
}

static int px(int size) { return MulDiv(size,dpi,96); }
static HWND item(const wchar_t *type, DWORD style, int id, int x, int y, int width, int height) {
    HWND h = CreateWindowW(type, L"", style|WS_CHILD|WS_VISIBLE, px(x), px(y), px(width), px(height),
        window, (HMENU)(INT_PTR)id, GetModuleHandleW(NULL), NULL);
    SendMessageW(h, WM_SETFONT, (WPARAM)font, FALSE);
    return h;
}

static int start(void) {
    INITCOMMONCONTROLSEX init = {sizeof(init), ICC_PROGRESS_CLASS};
    WNDCLASSW cls = {0};
    MONITORINFO area = {0};
    POINT cursor;
    area.cbSize = sizeof area;
    InitCommonControlsEx(&init);
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    GetCursorPos(&cursor);
    GetMonitorInfoW(MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY), &area);
    cls.lpfnWndProc = events;
    cls.lpszClassName = L"RibEditorInstall";
    cls.hInstance = GetModuleHandleW(NULL);
    cls.hbrBackground = (HBRUSH)GetStockObject(WHITE_BRUSH);
    cls.hCursor = LoadCursorW(NULL, IDC_ARROW);
    if (!RegisterClassW(&cls)) return 0;
    window = CreateWindowExW(WS_EX_TOPMOST|WS_EX_CONTROLPARENT, cls.lpszClassName, L"ROM-in-a-Box",
        WS_POPUP|WS_BORDER, area.rcWork.left, area.rcWork.top, 1, 1, NULL, NULL, cls.hInstance, NULL);
    if (!window) return 0;
    dpi = GetDpiForWindow(window);
    SetWindowPos(window, HWND_TOPMOST, (area.rcWork.left+area.rcWork.right-px(450))/2,
        (area.rcWork.top+area.rcWork.bottom-px(240))/2,px(450),px(240),0);
    font = CreateFontW(-px(16),0,0,0,FW_NORMAL,0,0,0,DEFAULT_CHARSET,0,0,0,0,L"Segoe UI");
    bold = CreateFontW(-px(21),0,0,0,FW_BOLD,0,0,0,DEFAULT_CHARSET,0,0,0,0,L"Segoe UI");
    heading = item(L"STATIC",SS_NOPREFIX,0,24,18,402,32);
    SendMessageW(heading, WM_SETFONT, (WPARAM)bold, FALSE);
    text = item(L"STATIC",SS_NOPREFIX,0,24,58,402,94);
    bar = item(PROGRESS_CLASSW,PBS_SMOOTH,0,24,157,402,10);
    cancel = item(L"BUTTON",WS_TABSTOP,IDCANCEL,207,186,100,34);
    SetWindowTextW(cancel,L"Cancel");
    accept = item(L"BUTTON",WS_TABSTOP|BS_DEFPUSHBUTTON,IDOK,318,186,108,34);
    return heading && text && cancel && accept && bar;
}

static void label(HWND h, const char *s) {
    wchar_t buffer[512], previous[512];
    GetWindowTextW(h,previous,512);
    if (MultiByteToWideChar(CP_UTF8,0,s,-1,buffer,512) && wcscmp(previous,buffer))
        SetWindowTextW(h,buffer);
}

int show_dialog(const char *title,const char *body,const char *action,double fraction,int cancellable) {
    static int spinning;
    MSG msg;
    if (!window && !start()) return -1;
    label(heading,title);
    label(text,body);
    label(accept,action);
    ShowWindow(accept,*action ? SW_SHOWNA : SW_HIDE);
    EnableWindow(cancel,cancellable);
    ShowWindow(bar,fraction > 1 ? SW_HIDE : SW_SHOWNA);
    if ((fraction < 0) != spinning) {
        spinning = fraction < 0;
        SetWindowLongPtrW(bar,GWL_STYLE,(GetWindowLongPtrW(bar,GWL_STYLE)&~PBS_MARQUEE)|(spinning ? PBS_MARQUEE : 0));
        SendMessageW(bar,PBM_SETMARQUEE,spinning,50);
    }
    if (fraction>=0 && fraction<=1) SendMessageW(bar,PBM_SETPOS,(WPARAM)(fraction*100),0);
    if (!IsWindowVisible(window)) {
        ShowWindow(window,SW_SHOW);
        SetForegroundWindow(window);
        SetFocus(accept);
    }
    answer=0;
    while (PeekMessageW(&msg,NULL,0,0,PM_REMOVE)) {
        if (!IsDialogMessageW(window,&msg)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    return answer;
}
