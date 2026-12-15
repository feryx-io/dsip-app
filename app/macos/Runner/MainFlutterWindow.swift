import Cocoa
import FlutterMacOS

class MainFlutterWindow: NSWindow {
  override func awakeFromNib() {
    let flutterViewController = FlutterViewController()
    let windowFrame = self.frame
    self.contentViewController = flutterViewController
    self.setFrame(windowFrame, display: true)

    RegisterGeneratedPlugins(registry: flutterViewController)
    Links.shared.listen(flutterViewController.engine.binaryMessenger)

    super.awakeFromNib()
  }
}

/// The dsip: links macOS opens the app with, for the app (`lib/src/tray.dart`). One that comes before the app
/// listens (the link started it) waits for its `takeLink`; from then each is its `link`.
class Links {
  static let shared = Links()
  /// The longest link taken (the app's own bound, lib/src/invite_link.dart).
  static let longest = 2048

  private var channel: FlutterMethodChannel?
  private var waiting: String?
  private var listening = false

  func listen(_ messenger: FlutterBinaryMessenger) {
    let channel = FlutterMethodChannel(name: "dsip/tray", binaryMessenger: messenger)
    channel.setMethodCallHandler { [weak self] call, result in
      guard let self = self, call.method == "takeLink" else {
        result(FlutterMethodNotImplemented)
        return
      }
      self.listening = true
      result(self.waiting)
      self.waiting = nil
    }
    self.channel = channel
  }

  func open(_ link: String) {
    if link.utf8.count > Links.longest { return }
    if listening, let channel = channel {
      channel.invokeMethod("link", arguments: link)
    } else {
      waiting = link
    }
  }
}
