#ifndef RUNNER_FLUTTER_WINDOW_H_
#define RUNNER_FLUTTER_WINDOW_H_

#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>

#include <memory>

#include "tray.h"
#include "video_texture.h"
#include "win32_window.h"

// A window that does nothing but host a Flutter view.
class FlutterWindow : public Win32Window {
 public:
  // Creates a new FlutterWindow hosting a Flutter view running |project|.
  explicit FlutterWindow(const flutter::DartProject& project);
  virtual ~FlutterWindow();

 protected:
  // Win32Window:
  bool OnCreate() override;
  void OnDestroy() override;
  LRESULT MessageHandler(HWND window, UINT const message, WPARAM const wparam,
                         LPARAM const lparam) noexcept override;

 private:
  // The project to run.
  flutter::DartProject project_;

  // The Flutter instance hosted by this window.
  std::unique_ptr<flutter::FlutterViewController> flutter_controller_;

  // Video calls' pictures on textures (video_texture.cpp).
  std::unique_ptr<VideoTextures> video_;

  // The app in the notification area: closing the window hides it there
  // (tray.cpp).
  std::unique_ptr<Tray> tray_;

  // Whether the window has been put where it was left: from then on, where it
  // is moved to is kept.
  bool placed_ = false;
};

#endif  // RUNNER_FLUTTER_WINDOW_H_
