#include "flutter_window.h"

#include <optional>

#include "flutter/generated_plugin_registrant.h"
#include "window_place.h"

FlutterWindow::FlutterWindow(const flutter::DartProject& project)
    : project_(project) {}

FlutterWindow::~FlutterWindow() {}

bool FlutterWindow::OnCreate() {
  if (!Win32Window::OnCreate()) {
    return false;
  }

  const bool maximized = RestoreWindowPlace(GetHandle());
  placed_ = true;

  RECT frame = GetClientArea();

  // The size here must match the window dimensions to avoid unnecessary surface
  // creation / destruction in the startup path.
  flutter_controller_ = std::make_unique<flutter::FlutterViewController>(
      frame.right - frame.left, frame.bottom - frame.top, project_);
  // Ensure that basic setup of the controller was successful.
  if (!flutter_controller_->engine() || !flutter_controller_->view()) {
    return false;
  }
  RegisterPlugins(flutter_controller_->engine());
  video_ = std::make_unique<VideoTextures>(flutter_controller_->engine(), GetHandle());
  tray_ = std::make_unique<Tray>(flutter_controller_->engine(), GetHandle());
  SetChildContent(flutter_controller_->view()->GetNativeWindow());

  flutter_controller_->engine()->SetNextFrameCallback([this, maximized]() {
    ::ShowWindow(GetHandle(), maximized ? SW_SHOWMAXIMIZED : SW_SHOWNORMAL);
  });

  // Flutter can complete the first frame before the "show window" callback is
  // registered. The following call ensures a frame is pending to ensure the
  // window is shown. It is a no-op if the first frame hasn't completed yet.
  flutter_controller_->ForceRedraw();

  return true;
}

void FlutterWindow::OnDestroy() {
  // the textures go before the engine they are registered with; the tray's
  // icon with the window
  video_ = nullptr;
  tray_ = nullptr;
  if (flutter_controller_) {
    flutter_controller_ = nullptr;
  }

  Win32Window::OnDestroy();
}

LRESULT
FlutterWindow::MessageHandler(HWND hwnd, UINT const message,
                              WPARAM const wparam,
                              LPARAM const lparam) noexcept {
  // Where the user leaves the window, before the tray hides it. A move or a
  // resize by hand ends in WM_EXITSIZEMOVE; one by the keyboard is kept when
  // the window is closed.
  if (placed_ && (message == WM_EXITSIZEMOVE || message == WM_CLOSE ||
                  message == WM_ENDSESSION ||
                  (message == WM_SIZE && wparam == SIZE_MAXIMIZED))) {
    SaveWindowPlace(hwnd);
  }

  // The tray first: a close hides the window, and Flutter would end the app.
  if (tray_) {
    std::optional<LRESULT> result =
        tray_->Handle(hwnd, message, wparam, lparam);
    if (result) {
      return *result;
    }
  }

  // Give Flutter, including plugins, an opportunity to handle window messages.
  if (flutter_controller_) {
    std::optional<LRESULT> result =
        flutter_controller_->HandleTopLevelWindowProc(hwnd, message, wparam,
                                                      lparam);
    if (result) {
      return *result;
    }
  }

  switch (message) {
    case WM_FONTCHANGE:
      flutter_controller_->engine()->ReloadSystemFonts();
      break;
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}
