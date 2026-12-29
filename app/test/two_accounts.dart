import 'package:dsip_app/src/accounts.dart';

import 'fake_client.dart';

/// The fixtures' conversation, by its group.
const talk = 'MDFNNkVLUlRWRzNDNTVERk1RNDAxRzNNQTk';

/// Up to five accounts: their ids and what the user calls them.
const ids = [firstAccount, 'b2', 'c3', 'd4', 'e5'];
const names = ['Personal', 'Work', 'Club', 'Family', 'A name rather longer than most'];

/// The settings file of the first [n] accounts, their folders in [dir]; of one alone, as before there were accounts.
Map<String, dynamic> fileOf(int n, String dir) {
  Map<String, dynamic> file = {'identity': '$dir/identity', 'relay': 'wss://relay.example.com:8443/dsip'};
  if (n == 1) return file;
  file = withLabel(file, firstAccount, label: names[0]);
  for (var i = 1; i < n; i++) {
    file = withAccount(file, ids[i], names[i], {'identity': '$dir/identity-${ids[i]}', 'relay': 'wss://relay$i.example/dsip'});
  }
  return file;
}

/// Account [i]'s state: the fixture's; for the second and later, its one call rings in (its id its own: the accounts
/// share one set of them) and everything else is of the same people, conversation and sessions.
Map<String, dynamic> stateOf(int i) {
  final state = fixture()['state'] as Map<String, dynamic>;
  if (i == 0) return state;
  state['me'] = {...state['me'] as Map<String, dynamic>, 'identity': 'did:key:z6MkAlice$i', 'display_name': i == 1 ? 'Alice at work' : 'Alice $i'};
  final calls = (state['calls'] as List).cast<Map<String, dynamic>>();
  state['calls'] = i == 1 ? [{...calls.last, 'id': 13}] : <dynamic>[];
  state['voice'] = <String, dynamic>{};
  for (final c in (state['history'] as List).cast<Map<String, dynamic>>()) {
    c['ended_at'] = (c['ended_at'] as int) - 3600 * i;
  }
  return state;
}
