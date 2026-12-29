#ifndef RUNNER_WINDOW_PLACE_H_
#define RUNNER_WINDOW_PLACE_H_

#include <windows.h>

// Where the user left the window, kept for the next start: its place and size
// when not maximized, and whether it is maximized. In the registry, under
// HKEY_CURRENT_USER\Software\Feryx\DSIP.

// Puts `window`, not shown yet, where it was left. Leaves it where it is when
// nothing is kept, or when that place is on no screen there is now. Returns
// whether it is to be shown maximized.
bool RestoreWindowPlace(HWND window);

// Keeps where `window` is.
void SaveWindowPlace(HWND window);

#endif  // RUNNER_WINDOW_PLACE_H_
