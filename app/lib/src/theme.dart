import 'package:flutter/material.dart';

/// The Feryx palette (Obsidian and Electric Blue), as the design names its colours.
abstract final class Feryx {
  /// The app's background.
  static const obsidian = Color(0xFF0D0F12);

  /// The navigation bar and rail.
  static const carbon = Color(0xFF15181D);

  /// Messages that came in, text fields, raised surfaces.
  static const graphite = Color(0xFF252A32);

  /// Messages sent from here.
  static const deepBlue = Color(0xFF244A78);

  /// The accent: the selected tab's icon, buttons, links.
  static const electricBlue = Color(0xFF649CFF);

  /// Primary text.
  static const platinum = Color(0xFFF4F6FA);

  /// Secondary text.
  static const silver = Color(0xFF8895A7);

  /// Presence: available. Green is kept for presence and for what succeeded.
  static const emerald = Color(0xFF3DDC97);

  /// Presence: busy, do not disturb; errors.
  static const red = Color(0xFFEF4444);

  /// Presence: away.
  static const amber = Color(0xFFF59E0B);
}

/// The colours the Material scheme has no place for: presence, and the two kinds of message bubble.
@immutable
class FeryxColors extends ThemeExtension<FeryxColors> {
  const FeryxColors({
    required this.online,
    required this.busy,
    required this.away,
    required this.incoming,
    required this.outgoing,
    required this.onOutgoing,
    required this.onOutgoingMuted,
    required this.accounts,
  });

  /// What tells the user's accounts apart, always beside their names: none is a colour kept for presence or errors.
  final List<Color> accounts;

  final Color online;
  final Color busy;
  final Color away;

  /// A message that came in: its bubble.
  final Color incoming;

  /// A message sent from here: its bubble, its text, and its time.
  final Color outgoing;
  final Color onOutgoing;
  final Color onOutgoingMuted;

  static FeryxColors of(BuildContext context) => Theme.of(context).extension<FeryxColors>()!;

  @override
  FeryxColors copyWith() => this;

  @override
  FeryxColors lerp(FeryxColors? other, double t) => other == null || t < 0.5 ? this : other;
}

const _accountsDark = [Color(0xFF649CFF), Color(0xFFF472B6), Color(0xFFB794F6), Color(0xFF22D3EE), Color(0xFFD6B98C), Color(0xFF94A3B8)];
const _accountsLight = [Color(0xFF2F6FE0), Color(0xFFDB2777), Color(0xFF7C3AED), Color(0xFF0E7490), Color(0xFF8A6A32), Color(0xFF64748B)];

/// The dark scheme: the palette itself.
final ColorScheme feryxDark = ColorScheme.fromSeed(seedColor: Feryx.electricBlue, brightness: Brightness.dark).copyWith(
  surface: Feryx.obsidian,
  surfaceDim: Feryx.obsidian,
  surfaceContainerLowest: Feryx.obsidian,
  surfaceContainerLow: Feryx.carbon,
  surfaceContainer: Feryx.carbon,
  surfaceContainerHigh: const Color(0xFF1D2128),
  surfaceContainerHighest: Feryx.graphite,
  onSurface: Feryx.platinum,
  onSurfaceVariant: Feryx.silver,
  outline: const Color(0xFF5B6675),
  outlineVariant: Feryx.graphite,
  primary: Feryx.electricBlue,
  onPrimary: Feryx.obsidian,
  primaryContainer: Feryx.deepBlue,
  onPrimaryContainer: Feryx.platinum,
  secondary: Feryx.electricBlue,
  onSecondary: Feryx.obsidian,
  secondaryContainer: Feryx.deepBlue,
  onSecondaryContainer: Feryx.platinum,
  error: Feryx.red,
  onError: Feryx.obsidian,
  surfaceTint: Colors.transparent,
);

/// The light scheme: the same accent on a light ground, for a system set to light.
final ColorScheme feryxLight = ColorScheme.fromSeed(seedColor: const Color(0xFF2F6FE0), brightness: Brightness.light);

/// The app's theme at [brightness]: the palette, the tabs lit by the accent with no pill behind them, and text fields
/// as rounded filled boxes.
ThemeData feryxTheme(Brightness brightness) {
  final dark = brightness == Brightness.dark;
  final c = dark ? feryxDark : feryxLight;
  final field = dark ? Feryx.graphite : c.surfaceContainerHighest;
  // filled, its label inside the box; a line under it only while it is typed in, or wrong
  UnderlineInputBorder box(BorderSide side) => UnderlineInputBorder(borderRadius: BorderRadius.circular(16), borderSide: side);
  WidgetStateProperty<T> lit<T>(T Function(Color) of) =>
      WidgetStateProperty.resolveWith((states) => of(states.contains(WidgetState.selected) ? c.primary : c.onSurfaceVariant));
  final base = ThemeData(
    colorScheme: c,
    fontFamily: 'Inter',
    scaffoldBackgroundColor: c.surface,
    extensions: [
      FeryxColors(
        online: dark ? Feryx.emerald : const Color(0xFF16A36A),
        busy: dark ? Feryx.red : const Color(0xFFDC2626),
        away: dark ? Feryx.amber : const Color(0xFFD97706),
        incoming: field,
        outgoing: dark ? Feryx.deepBlue : c.primaryContainer,
        onOutgoing: dark ? Feryx.platinum : c.onPrimaryContainer,
        accounts: dark ? _accountsDark : _accountsLight,
        onOutgoingMuted: (dark ? Feryx.platinum : c.onPrimaryContainer).withValues(alpha: 0.8),
      ),
    ],
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: c.surfaceContainer,
      indicatorColor: Colors.transparent,
      iconTheme: lit((color) => IconThemeData(color: color)),
      labelTextStyle: lit((color) => TextStyle(fontFamily: 'Inter', fontSize: 12, fontWeight: FontWeight.w500, letterSpacing: 0, color: color)),
    ),
    navigationRailTheme: NavigationRailThemeData(
      backgroundColor: c.surfaceContainer,
      useIndicator: false,
      indicatorColor: Colors.transparent,
      selectedIconTheme: IconThemeData(color: c.primary),
      unselectedIconTheme: IconThemeData(color: c.onSurfaceVariant),
      selectedLabelTextStyle: TextStyle(fontFamily: 'Inter', fontSize: 12, fontWeight: FontWeight.w500, letterSpacing: 0, color: c.primary),
      unselectedLabelTextStyle: TextStyle(fontFamily: 'Inter', fontSize: 12, fontWeight: FontWeight.w500, letterSpacing: 0, color: c.onSurfaceVariant),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: field,
      border: box(BorderSide.none),
      enabledBorder: box(BorderSide.none),
      focusedBorder: box(BorderSide(color: c.primary, width: 2)),
      errorBorder: box(BorderSide(color: c.error)),
      focusedErrorBorder: box(BorderSide(color: c.error, width: 2)),
      hintStyle: TextStyle(color: c.onSurfaceVariant),
    ),
    dividerTheme: DividerThemeData(color: c.outlineVariant),
  );
  final text = feryxText(base.textTheme);
  return base.copyWith(
    textTheme: text,
    // a name in a list: 16, medium; what is said under it: 13, muted
    listTileTheme: ListTileThemeData(
      titleTextStyle: text.bodyLarge?.copyWith(fontWeight: FontWeight.w500),
      subtitleTextStyle: text.bodySmall?.copyWith(fontSize: 13, color: c.onSurfaceVariant),
    ),
  );
}

/// The design's type scale on [base]: screen headings 22 semibold, section headings 16 semibold, names 16, message
/// text 15, times 11 and 12; and no letter spacing (Material's own spreads Inter, which is already wide).
TextTheme feryxText(TextTheme base) {
  TextStyle? of(TextStyle? style, {double? size, FontWeight? weight, double spacing = 0}) =>
      style?.copyWith(fontFamily: 'Inter', fontSize: size, fontWeight: weight, letterSpacing: spacing);
  return base.copyWith(
    displayLarge: of(base.displayLarge),
    displayMedium: of(base.displayMedium),
    displaySmall: of(base.displaySmall),
    headlineLarge: of(base.headlineLarge),
    headlineMedium: of(base.headlineMedium),
    headlineSmall: of(base.headlineSmall, size: 22, weight: FontWeight.w600, spacing: -0.2),
    titleLarge: of(base.titleLarge, size: 20, weight: FontWeight.w600, spacing: -0.2),
    titleMedium: of(base.titleMedium, size: 16, weight: FontWeight.w600),
    titleSmall: of(base.titleSmall, size: 14, weight: FontWeight.w600),
    bodyLarge: of(base.bodyLarge, size: 16),
    bodyMedium: of(base.bodyMedium, size: 15),
    bodySmall: of(base.bodySmall, size: 12),
    labelLarge: of(base.labelLarge, size: 14, weight: FontWeight.w500),
    labelMedium: of(base.labelMedium, size: 12, weight: FontWeight.w500),
    labelSmall: of(base.labelSmall, size: 11, weight: FontWeight.w500),
  );
}

/// A message field's decoration: the theme's filled box, rounder and lower, with [hint].
InputDecoration composeDecoration(String hint) => InputDecoration(
  hintText: hint,
  isDense: true,
  contentPadding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
  border: OutlineInputBorder(borderRadius: BorderRadius.circular(20), borderSide: BorderSide.none),
  enabledBorder: OutlineInputBorder(borderRadius: BorderRadius.circular(20), borderSide: BorderSide.none),
  focusedBorder: OutlineInputBorder(borderRadius: BorderRadius.circular(20), borderSide: BorderSide.none),
);

/// One fact about a connection or its security, as a small mark and a few words: end-to-end encrypted, through a
/// relay, waiting to be delivered. Said only where the app knows it of the protocol's own state.
class Signal extends StatelessWidget {
  const Signal({super.key, required this.icon, required this.label, this.tooltip, this.good = false});
  final IconData icon;
  final String label;

  /// More of it, when pointed at or held.
  final String? tooltip;

  /// Whether it is one that says something is protected: drawn in the colour kept for what succeeded.
  final bool good;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final row = Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        ExcludeSemantics(child: Icon(icon, size: 14, color: good ? FeryxColors.of(context).online : scheme.onSurfaceVariant)),
        const SizedBox(width: 4),
        Flexible(
          child: Text(
            label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: Theme.of(context).textTheme.bodySmall?.copyWith(color: scheme.onSurfaceVariant),
          ),
        ),
      ],
    );
    return tooltip == null ? row : Tooltip(message: tooltip, child: row);
  }
}
