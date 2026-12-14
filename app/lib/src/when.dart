import 'package:flutter/foundation.dart';

/// Whether times are shown in UTC and not the device's zone: set by a test that draws a screen, so its picture is the
/// same wherever it is made.
@visibleForTesting
bool timesInUtc = false;

/// The moment [unixSeconds] names, in the device's time zone, to show.
DateTime shownTime(int unixSeconds) => DateTime.fromMillisecondsSinceEpoch(unixSeconds * 1000, isUtc: timesInUtc);

/// The moment it is now: a test that draws a screen sets it, so "today" is the same day whenever it is made.
@visibleForTesting
DateTime Function() clock = DateTime.now;

/// How many days before today the moment [unixSeconds] fell on, by the calendar where times are shown: 0 today,
/// 1 yesterday.
int daysAgo(int unixSeconds) {
  final at = shownTime(unixSeconds);
  final now = timesInUtc ? clock().toUtc() : clock().toLocal();
  return DateTime.utc(now.year, now.month, now.day).difference(DateTime.utc(at.year, at.month, at.day)).inDays;
}
