import 'package:flutter/foundation.dart';

/// Whether times are shown in UTC and not the device's zone: set by a test that draws a screen, so its picture is the
/// same wherever it is made.
@visibleForTesting
bool timesInUtc = false;

/// The moment [unixSeconds] names, in the device's time zone, to show.
DateTime shownTime(int unixSeconds) => DateTime.fromMillisecondsSinceEpoch(unixSeconds * 1000, isUtc: timesInUtc);
