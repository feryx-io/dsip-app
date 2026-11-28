import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:image/image.dart' as img;

/// The most a profile card's picture may be, in bytes (core §19.4).
const cardPictureMaxBytes = 4096;

/// The image file in [bytes] as a picture a profile card can carry: its middle square, small, as a JPEG of at most
/// [cardPictureMaxBytes]; null when [bytes] is no image this app reads.
///
/// A card is sealed into an introduction, which is small by design, so the picture is a thumbnail: 128 pixels across
/// when that fits, smaller or coarser until it does.
Uint8List? shrinkCardPicture(Uint8List bytes) {
  final img.Image? decoded;
  try {
    decoded = img.decodeImage(bytes);
  } catch (_) {
    return null;
  }
  if (decoded == null) return null;
  // as the camera held it, not as the file stores it
  return _fit(img.bakeOrientation(decoded));
}

/// [upright]'s middle square as a JPEG a card can carry; null when none of the sizes tried fits.
Uint8List? _fit(img.Image upright) {
  final side = upright.width < upright.height ? upright.width : upright.height;
  final square = img.copyCrop(
    upright,
    x: (upright.width - side) ~/ 2,
    y: (upright.height - side) ~/ 2,
    width: side,
    height: side,
  );
  for (final size in const [128, 96, 64, 48, 32]) {
    final small = side <= size
        ? square
        : img.copyResize(square, width: size, height: size, interpolation: img.Interpolation.average);
    for (final quality in const [80, 65, 50, 35]) {
      final jpeg = img.encodeJpg(small, quality: quality);
      if (jpeg.length <= cardPictureMaxBytes) return jpeg;
    }
  }
  return null;
}

/// [shrinkCardPicture], off the screen's thread: a large photo takes a moment. A file that reader does not know goes
/// to the platform's own ([shrinkCardPictureWithPlatform]).
Future<Uint8List?> shrinkCardPictureInBackground(Uint8List bytes) async =>
    await compute(shrinkCardPicture, bytes) ?? await shrinkCardPictureWithPlatform(bytes);

/// [shrinkCardPicture] for a file only the platform reads: HEIC, which a phone's camera may save and its gallery
/// offers as an image like any other, and whatever else the system decodes. Null when the platform does not read it
/// either.
Future<Uint8List?> shrinkCardPictureWithPlatform(Uint8List bytes) async {
  final int width, height;
  final ByteData pixels;
  try {
    // decoded small: a card's picture is at most 128 across, and a camera's photo is thousands
    final codec = await ui.instantiateImageCodec(bytes, targetWidth: 512, allowUpscaling: false);
    final image = (await codec.getNextFrame()).image;
    final data = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
    (width, height) = (image.width, image.height);
    image.dispose();
    codec.dispose();
    if (data == null) return null;
    pixels = data;
  } catch (_) {
    return null;
  }
  // the platform turned it upright already
  return _fit(
    img.Image.fromBytes(width: width, height: height, bytes: pixels.buffer, numChannels: 4, order: img.ChannelOrder.rgba),
  );
}
