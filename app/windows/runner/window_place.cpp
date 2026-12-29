#include "window_place.h"

namespace {

constexpr wchar_t kKey[] = L"Software\\Feryx\\DSIP";
constexpr wchar_t kValue[] = L"WindowPlace";

// left, top, right, bottom of the window when not maximized, and whether it is.
struct Place {
  LONG rect[4];
  LONG maximized;
};

// Smaller than this is no window anyone left on purpose.
constexpr LONG kLeast = 200;

}  // namespace

bool RestoreWindowPlace(HWND window) {
  Place place{};
  DWORD size = sizeof(place);
  if (::RegGetValueW(HKEY_CURRENT_USER, kKey, kValue, RRF_RT_REG_BINARY,
                     nullptr, &place, &size) != ERROR_SUCCESS ||
      size != sizeof(place)) {
    return false;
  }
  RECT rect{place.rect[0], place.rect[1], place.rect[2], place.rect[3]};
  if (rect.right - rect.left < kLeast || rect.bottom - rect.top < kLeast) {
    return false;
  }
  // The top of it, where it is taken hold of, has to be on a screen: one may
  // have been unplugged since.
  RECT top = rect;
  top.bottom = top.top + 40;
  if (!::MonitorFromRect(&top, MONITOR_DEFAULTTONULL)) {
    return place.maximized != 0;
  }
  WINDOWPLACEMENT placement{};
  placement.length = sizeof(placement);
  placement.showCmd = SW_HIDE;
  placement.rcNormalPosition = rect;
  // Twice: moved to a screen of another scale the window is resized for it
  // (WM_DPICHANGED), and the second time it is on that screen already.
  ::SetWindowPlacement(window, &placement);
  ::SetWindowPlacement(window, &placement);
  return place.maximized != 0;
}

void SaveWindowPlace(HWND window) {
  WINDOWPLACEMENT placement{};
  placement.length = sizeof(placement);
  if (!::GetWindowPlacement(window, &placement)) {
    return;
  }
  const bool maximized =
      ::IsZoomed(window) ||
      (::IsIconic(window) && (placement.flags & WPF_RESTORETOMAXIMIZED) != 0);
  const RECT& r = placement.rcNormalPosition;
  const Place place{{r.left, r.top, r.right, r.bottom}, maximized ? 1 : 0};
  ::RegSetKeyValueW(HKEY_CURRENT_USER, kKey, kValue, REG_BINARY, &place,
                    sizeof(place));
}
