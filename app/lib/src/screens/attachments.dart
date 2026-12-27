import 'dart:io';

import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:path_provider/path_provider.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../l10n/app_localizations.dart';
import '../client/models.dart';

/// Attachments (M§8.2, M§8.4): a file the user picks to send, and an image or file in a conversation, shown, opened
/// with the system's app for it, or saved where the user chooses.

/// A file the user picks to send: its path on this device, which the app reads, and its name. A picked file with no
/// path of its own (an Android content URI) is copied to the app's temporary folder first. Null when they go back.
/// Tests set it.
Future<(String, String)?> Function() pickToSend = () async {
  final file = await FilePicker.pickFile();
  if (file == null) return null;
  final path = file.path;
  if (path != null) return (path, file.name);
  final dir = Directory('${(await getTemporaryDirectory()).path}${Platform.pathSeparator}dsip-send');
  await dir.create(recursive: true);
  final copy = File('${dir.path}${Platform.pathSeparator}${file.name.replaceAll(RegExp(r'[\\/]'), '_')}');
  await copy.writeAsBytes(await file.readAsBytes());
  return (copy.path, file.name);
};

/// Open [path], of media type [type] when known, with the system's app for it; whether it did. Tests set it. Android
/// refuses another app a file: URI, so there it goes as a content: one (`openFile`, MainActivity.kt).
Future<bool> Function(String path, String? type) openAttachment = (path, type) async => Platform.isAndroid
    ? await const MethodChannel('dsip/mobile').invokeMethod<bool>('openFile', {'path': path, 'type': type}) ?? false
    : launchUrl(Uri.file(path));

/// The kinds of file "Open" hands to the system's app for them: pictures, sound, video, PDF and plain text. A file's
/// name is its sender's, and so is its ending: anything else (a program, a script, a shortcut, an installer) is saved
/// where the user chooses and opened from there, by them, as a file they put there.
const _opened = {
  'jpg', 'jpeg', 'png', 'gif', 'webp', 'bmp', 'heic',
  'mp3', 'm4a', 'aac', 'ogg', 'opus', 'wav', 'flac',
  'mp4', 'm4v', 'mov', 'webm', 'mkv',
  'pdf', 'txt',
};

/// Whether the file at [path] is one "Open" hands to the system ([_opened]), by the ending of its name.
bool opensDirectly(String path) {
  final name = path.split(RegExp(r'[\\/]')).last.trimRight();
  final dot = name.lastIndexOf('.');
  return dot > 0 && _opened.contains(name.substring(dot + 1).toLowerCase());
}

/// [name] in at most [max] characters with its ending kept: a long name loses its middle, never what kind of file it
/// says it is.
String shownName(String name, {int max = 40}) {
  final n = name.trim().replaceAll(RegExp(r'\s+'), ' ');
  return n.length <= max ? n : '${n.substring(0, max - 15)}…${n.substring(n.length - 14)}';
}

/// Save the file at [path] where the user chooses, offered as [name]; whether it was saved. Tests set it.
Future<bool> Function(String name, String path) saveAttachment = (name, path) async =>
    await FilePicker.saveFile(fileName: name, bytes: await File(path).readAsBytes()) != null;

/// [bytes] for people: `512 B`, `48 KB`, `1.2 MB`.
String sizeText(int bytes) => switch (bytes) {
  < 1024 => '$bytes B',
  < 1024 * 1024 => '${(bytes / 1024).round()} KB',
  _ => '${(bytes / (1024 * 1024)).toStringAsFixed(1)} MB',
};

/// An attachment in a message: an image shown once it is here, else a card with its name and size, to open or save.
class AttachmentView extends StatelessWidget {
  const AttachmentView({super.key, required this.message, required this.color, this.fetch});
  final MessageView message;

  /// Fetch the attachment, when it waits for the user.
  final VoidCallback? fetch;

  /// The text colour of the bubble it is in.
  final Color color;

  Future<void> _open(BuildContext context, String path) async {
    final s = Strings.of(context);
    final messenger = ScaffoldMessenger.of(context);
    bool opened;
    try {
      opened = await openAttachment(path, null);
    } catch (_) {
      opened = false;
    }
    if (!opened) messenger.showSnackBar(SnackBar(content: Text(s.attachmentNotOpened)));
  }

  Future<void> _save(BuildContext context, String name, String path) async {
    final s = Strings.of(context);
    final messenger = ScaffoldMessenger.of(context);
    try {
      if (await saveAttachment(name, path)) messenger.showSnackBar(SnackBar(content: Text(s.attachmentSaved)));
    } catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(s.commandFailed('$e'))));
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final m = message;
    final name = m.name ?? m.kind;
    final path = m.path;
    final style = TextStyle(color: color);
    final image = m.kind == 'image' || (m.contentType?.startsWith('image/') ?? false);
    // low: the name over its size, then what can be done with it, on a surface a shade off the bubble's
    final button = TextButton.styleFrom(
      foregroundColor: color,
      backgroundColor: color.withValues(alpha: 0.14),
      padding: const EdgeInsets.symmetric(horizontal: 12),
      minimumSize: const Size(48, 36),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
      textStyle: const TextStyle(fontFamily: 'Inter', fontSize: 13, fontWeight: FontWeight.w600, letterSpacing: 0),
    );
    final card = Container(
      padding: const EdgeInsets.fromLTRB(10, 4, 4, 4),
      decoration: BoxDecoration(color: color.withValues(alpha: 0.07), borderRadius: BorderRadius.circular(10)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(image ? Icons.image_outlined : Icons.insert_drive_file_outlined, color: color, size: 20),
          const SizedBox(width: 8),
          Flexible(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(shownName(name), style: style.copyWith(fontSize: 14, fontWeight: FontWeight.w500), overflow: TextOverflow.ellipsis, maxLines: 1),
                Text(
                  m.waits != null
                      ? s.attachmentWaits(sizeText(m.waits!.size), m.waits!.host)
                      : (path == null ? s.attachmentFetching : (m.size == null ? '' : sizeText(m.size!))),
                  style: style.copyWith(fontSize: 12, color: color.withValues(alpha: 0.75)),
                ),
              ],
            ),
          ),
          if (m.waits != null && fetch != null) ...[
            const SizedBox(width: 8),
            TextButton(key: Key('fetch-${m.id}'), style: button, onPressed: fetch, child: Text(s.attachmentFetch)),
          ],
          if (path != null) ...[
            const SizedBox(width: 8),
            if (opensDirectly(path)) ...[
              TextButton(key: Key('open-${m.id}'), style: button, onPressed: () => _open(context, path), child: Text(s.attachmentOpen)),
              const SizedBox(width: 4),
            ],
            TextButton(key: Key('save-${m.id}'), style: button, onPressed: () => _save(context, name, path), child: Text(s.attachmentSave)),
          ],
        ],
      ),
    );
    // the core read what size the picture says it is: one too large, or that does not say, is a file like any other
    if (!m.showable || path == null) return card;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        GestureDetector(
          onTap: opensDirectly(path) ? () => _open(context, path) : null,
          child: ClipRRect(
            borderRadius: BorderRadius.circular(8),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 240, maxWidth: 320),
              child: Image.file(
                File(path),
                key: Key('image-${m.id}'),
                // decoded at the size it is shown, whatever size the file says it is
                cacheWidth: 640,
                fit: BoxFit.contain,
                semanticLabel: name,
                errorBuilder: (_, _, _) => const SizedBox.shrink(),
              ),
            ),
          ),
        ),
        const SizedBox(height: 4),
        card,
      ],
    );
  }
}
