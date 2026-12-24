// What a window takes that does without mosaic_shell, for comparison with examples/hello.rs: one color, and it ends after the first frame.
#include <windows.h>

static LRESULT CALLBACK handle(HWND window, UINT message, WPARAM w, LPARAM l) {
    if (message != WM_PAINT) return DefWindowProcW(window, message, w, l);
    PAINTSTRUCT paint;
    HDC context = BeginPaint(window, &paint);
    FillRect(context, &paint.rcPaint, GetSysColorBrush(COLOR_HIGHLIGHT));
    EndPaint(window, &paint);
    PostQuitMessage(0);
    return 0;
}

int main(void) {
    WNDCLASSW class = {.lpfnWndProc = handle, .hInstance = GetModuleHandleW(NULL), .lpszClassName = L"Hello"};
    RegisterClassW(&class);
    HWND window = CreateWindowExW(0, L"Hello", L"Hello", WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 800, 600, NULL, NULL, class.hInstance, NULL);
    ShowWindow(window, SW_SHOWNORMAL);
    MSG message;
    while (GetMessageW(&message, NULL, 0, 0) > 0) DispatchMessageW(&message);
    DestroyWindow(window);
    return 0;
}
