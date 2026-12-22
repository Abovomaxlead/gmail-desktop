// Which of the sidebar's accounts may be linked, and which may receive a copy.

import { describe, it, expect } from 'vitest';
import { copyTargetEmails, linkableOwnEmails } from '../electron/auth/account-targets';

const authuser = (email: string) => ({ kind: 'authuser' as const, email });
const delegated = (email: string) => ({ kind: 'delegated' as const, email });

describe('linkableOwnEmails', () => {
  it('keeps own accounts of any domain in the order given', () => {
    const profiles = [authuser('b@media.nl'), authuser('a@maxlead.com'), authuser('c@gmail.com')];
    expect(linkableOwnEmails(profiles)).toEqual(['b@media.nl', 'a@maxlead.com', 'c@gmail.com']);
  });

  it('leaves out a delegated mailbox, which has no link of its own', () => {
    const profiles = [authuser('luca@abovomaxlead.nl'), delegated('info@abovomaxlead.nl')];
    expect(linkableOwnEmails(profiles)).toEqual(['luca@abovomaxlead.nl']);
  });
});

describe('copyTargetEmails', () => {
  const profiles = [
    authuser('luca@abovomaxlead.nl'),
    delegated('projectteam@media.nl'),
    authuser('luca@maxlead.com'),
    delegated('shared@elsewhere.example'),
  ];

  it('offers own and delegated mailboxes of any domain in sidebar order', () => {
    expect(copyTargetEmails(profiles, '')).toEqual([
      'luca@abovomaxlead.nl',
      'projectteam@media.nl',
      'luca@maxlead.com',
      'shared@elsewhere.example',
    ]);
  });

  it('leaves out the mailbox the drag came from', () => {
    expect(copyTargetEmails(profiles, 'projectteam@media.nl')).toEqual([
      'luca@abovomaxlead.nl',
      'luca@maxlead.com',
      'shared@elsewhere.example',
    ]);
  });
});
