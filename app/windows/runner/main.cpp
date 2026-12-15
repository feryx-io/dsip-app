#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <windows.h>

#include <cstring>
#include <string>
#include <vector>

#include "flutter_window.h"
#include "tray.h"
#include "utils.h"

int APIENTRY wWinMain(_In_ HINSTANCE instance, _In_opt_ HINSTANCE prev,
                      _In_ wchar_t *command_line, _In_ int show_command) {
  // Attach to console when present (e.g., 'flutter run') or create a
  // new console when running with a debugger.
  if (!::AttachConsole(ATTACH_PARENT_PROCESS) && ::IsDebuggerPresent()) {
    CreateAndAttachConsole();
  }

  // One DSIP a user: closed, it stays in the notification area (tray.cpp),
  // and started again it is the one running that comes forward, not a second
  // with the same identity.
  HANDLE once = ::CreateMutexW(nullptr, FALSE, L"com.feryx.dsip.running");
  if (once && ::GetLastError() == ERROR_ALREADY_EXISTS) {
    if (HWND running =
            ::FindWindowW(L"FLUTTER_RUNNER_WIN32_WINDOW", L"DSIP")) {
      DWORD process = 0;
      ::GetWindowThreadProcessId(running, &process);
      ::AllowSetForegroundWindow(process);
      // Started with a dsip: link ("Open in DSIP" on an invitation's page):
      // the one running is handed it, and comes forward.
      bool handed = false;
      for (const std::string& argument : GetCommandLineArguments()) {
        if (argument.size() > 5 && argument.size() <= kLinkMax &&
            ::_strnicmp(argument.c_str(), "dsip:", 5) == 0) {
          COPYDATASTRUCT data{};
          data.dwData = kLinkData;
          data.cbData = static_cast<DWORD>(argument.size());
          data.lpData = const_cast<char*>(argument.data());
          DWORD_PTR result = 0;
          handed = ::SendMessageTimeoutW(
                       running, WM_COPYDATA, 0,
                       reinterpret_cast<LPARAM>(&data), SMTO_ABORTIFHUNG,
                       5000, &result) != 0;
          break;
        }
      }
      if (!handed) {
        ::PostMessageW(running,
                       ::RegisterWindowMessageW(kShowRunningMessage), 0, 0);
      }
    }
    return EXIT_SUCCESS;
  }

  // Initialize COM, so that it is available for use in the library and/or
  // plugins.
  ::CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);

  flutter::DartProject project(L"data");

  std::vector<std::string> command_line_arguments =
      GetCommandLineArguments();

  project.set_dart_entrypoint_arguments(std::move(command_line_arguments));

  FlutterWindow window(project);
  Win32Window::Point origin(10, 10);
  Win32Window::Size size(1280, 720);
  if (!window.Create(L"DSIP", origin, size)) {
    return EXIT_FAILURE;
  }
  window.SetQuitOnClose(true);

  ::MSG msg;
  while (::GetMessage(&msg, nullptr, 0, 0)) {
    ::TranslateMessage(&msg);
    ::DispatchMessage(&msg);
  }

  ::CoUninitialize();
  return EXIT_SUCCESS;
}
