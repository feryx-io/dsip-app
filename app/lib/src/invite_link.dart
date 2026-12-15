/// Invitation links: this identity as a link to send (`https://feryx.io/add#i=…&n=…`), and as the link the system
/// opens the app with (`dsip:add?i=…&n=…`). A link carries who to reach and what they call themselves, and grants
/// nothing: whoever has it introduces themselves, and the one it names accepts or declines (core §19.4).
library;

/// Where an invitation link points.
const inviteBase = 'https://feryx.io/add';

/// What a scanned QR code starts with when it is an invitation (as [ScanPage] compares: in capitals).
const inviteScanPrefix = 'HTTPS://FERYX.IO/ADD#';

/// The link that invites someone to [did], who calls themselves [name].
String inviteLink(String did, {String? name}) {
  final n = name?.trim() ?? '';
  return '$inviteBase#i=${Uri.encodeQueryComponent(did)}${n.isEmpty ? '' : '&n=${Uri.encodeQueryComponent(n)}'}';
}

/// The link scheme the system hands to the app ("Open in DSIP" on the invitation's page): `dsip:add?i=…&n=…`.
const inviteScheme = 'dsip';

/// The invitation to [did] as the link the system opens the app with.
String inviteAppLink(String did, {String? name}) {
  final n = name?.trim() ?? '';
  return '$inviteScheme:add?i=${Uri.encodeQueryComponent(did)}${n.isEmpty ? '' : '&n=${Uri.encodeQueryComponent(n)}'}';
}

/// Who [text] names: an identity as typed (`did:…`), or an invitation link (the one sent, or the one the system
/// opens the app with), with the name it claims. Null when it is neither.
({String did, String? name})? parseInvite(String text) {
  final t = text.trim();
  if (t.startsWith('did:')) return t.contains(RegExp(r'\s')) ? null : (did: t, name: null);
  // longer than any invitation: not read at all
  if (t.length > 2048) return null;
  final uri = Uri.tryParse(t);
  if (uri == null) return null;
  final String carried;
  if (uri.scheme.toLowerCase() == inviteScheme && !uri.hasAuthority && uri.path == 'add') {
    carried = uri.query;
  } else if (uri.scheme.toLowerCase() == 'https' && uri.host.toLowerCase() == 'feryx.io' && uri.path == '/add') {
    carried = uri.fragment;
  } else {
    return null;
  }
  final Map<String, String> parts;
  try {
    parts = Uri.splitQueryString(carried);
  } on FormatException {
    return null;
  }
  final did = parts['i']?.trim() ?? '';
  if (!did.startsWith('did:') || did.contains(RegExp(r'\s'))) return null;
  final name = parts['n']?.trim() ?? '';
  return (did: did, name: name.isEmpty ? null : name);
}

/// [text] with an invitation link replaced by the identity it names: what a field that takes an identity sends on.
String identityIn(String text) => parseInvite(text)?.did ?? text.trim();
