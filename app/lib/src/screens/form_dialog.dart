import 'package:flutter/material.dart';

import '../../l10n/app_localizations.dart';
import '../controller.dart';
import 'accounts.dart';
import 'scan.dart';

/// A dialog of text fields, answered with their values (trimmed) once every one is filled (or at once, when [optional]);
/// null when cancelled.
class FormDialog extends StatefulWidget {
  const FormDialog({
    super.key,
    required this.title,
    required this.fields,
    this.hints = const [],
    this.action,
    this.lines = 1,
    this.initial = const [],
    this.optional = false,
    this.optionalFields = const {},
    this.scanPrefix,
    this.scanLabel,
    this.onScan,
    this.accounts,
    this.account,
  });
  final String title;
  final List<String> fields;
  final List<String?> hints;
  final String? action;
  final int lines;

  /// What the fields start with.
  final List<String> initial;

  /// Whether a field may be left empty.
  final bool optional;

  /// The fields (by index) that may be left empty when the others may not.
  final Set<int> optionalFields;

  /// What a QR code this dialog can be filled from starts with; null when it scans nothing. The button shows only
  /// where the device scans ([scanAvailable]).
  final String? scanPrefix;

  /// What the scan button says.
  final String? scanLabel;

  /// What a scanned code puts in the fields, by index: null leaves a field as it is.
  final List<String?> Function(String code)? onScan;

  /// Asks which account it is for too, when there are several: the answer is [Controller.from]. With [account], it is
  /// for that one, and says so.
  final Controller? accounts;
  final String? account;

  @override
  State<FormDialog> createState() => _FormDialogState();
}

class _FormDialogState extends State<FormDialog> {
  late final _controllers = [
    for (var i = 0; i < widget.fields.length; i++) TextEditingController(text: i < widget.initial.length ? widget.initial[i] : null),
  ];

  @override
  void dispose() {
    for (final c in _controllers) {
      c.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.accounts == null
      ? _build(context)
      : ListenableBuilder(listenable: widget.accounts!, builder: (context, _) => _build(context));

  Widget _build(BuildContext context) {
    final s = Strings.of(context);
    final several = widget.accounts?.several ?? false;
    final unpicked = several && widget.account == null && widget.accounts!.from == null;
    final values = [for (final c in _controllers) c.text.trim()];
    return AlertDialog(
      title: Text(widget.title),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (several)
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: widget.account == null
                    ? AccountFrom(controller: widget.accounts!)
                    : Padding(
                        padding: const EdgeInsets.only(bottom: 12),
                        child: AccountTag(controller: widget.accounts!, account: widget.account!),
                      ),
              ),
            for (var i = 0; i < widget.fields.length; i++)
              TextField(
                key: Key('field-$i'),
                controller: _controllers[i],
                minLines: i == 0 ? widget.lines : 1,
                maxLines: i == 0 ? widget.lines : 3,
                onChanged: (_) => setState(() {}),
                decoration: InputDecoration(
                  labelText: widget.fields[i],
                  helperText: i < widget.hints.length ? widget.hints[i] : null,
                ),
              ),
            if (widget.scanPrefix != null && widget.onScan != null && scanAvailable())
              Align(
                alignment: AlignmentDirectional.centerStart,
                child: TextButton.icon(
                  key: const Key('form-scan'),
                  icon: const Icon(Icons.qr_code_scanner),
                  label: Text(widget.scanLabel ?? s.scanButton),
                  onPressed: () async {
                    final code = await scanCode(context, widget.scanPrefix!);
                    if (code == null || !mounted) return;
                    final values = widget.onScan!(code);
                    setState(() {
                      for (var i = 0; i < values.length && i < _controllers.length; i++) {
                        if (values[i] != null) _controllers[i].text = values[i]!;
                      }
                    });
                  },
                ),
              ),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(
          // the fields as they are when pressed, not as they were drawn
          onPressed: unpicked ? null : widget.optional || [for (var i = 0; i < values.length; i++) if (!widget.optionalFields.contains(i)) values[i]].every((v) => v.isNotEmpty)
              ? () => Navigator.pop(context, [for (final c in _controllers) c.text.trim()])
              : null,
          child: Text(widget.action ?? widget.title),
        ),
      ],
    );
  }
}
