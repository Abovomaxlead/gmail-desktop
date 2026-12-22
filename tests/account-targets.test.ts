// Which of the sidebar's accounts are asked to link, and which may receive a copy.

import { describe, it, expect } from 'vitest';
import { copyTargetEmails, isLinkableDomain, linkableOwnEmails } from '../electron/auth/account-targets';
import { accountsNeedingReconnect } from '../electron/auth/oauth-health';

const authuser = (email: string) => ({ kind: 'authuser' as const, email });
const delegated = (email: string) => ({ kind: 'delegated' as const, email });

const WORK = ['luca@abovomaxlead.nl', 'luca@media.nl', 'luca@maxlead.com'];
const OTHER = ['luca@gmail.com', 'luca@maxlead.nl', 'luca@notmedia.nl', 'luca@mail.media.nl'];

const noToken = () => false;
const banner = (emails: string[], hasToken: (e: string) => boolean, refreshFailed = false) =>
  accountsNeedingReconnect({
    ownEmails: linkableOwnEmails(emails.map(authuser), hasToken),
    hasToken,
    refreshFailed: () => refreshFailed,
    scopesComplete: () => true,
  });

describe('isLinkableDomain', () => {
  it.each(WORK)('takes %s, whatever the casing or padding', (email) => {
    expect(isLinkableDomain(email)).toBe(true);
    expect(isLinkableDomain(`  ${email.toUpperCase()} `)).toBe(true);
  });

  it.each([...OTHER, 'media.nl', '@media.nl', 'luca@media.nl@gmail.com', ''])('refuses "%s"', (email) => {
    expect(isLinkableDomain(email)).toBe(false);
  });
});

describe('an own account without a token', () => {
  // A fresh install: detection found the accounts and nobody was asked for consent yet
  it('is in the banner on a work domain and nowhere else', () => {
    expect(banner([...WORK, ...OTHER], noToken)).toEqual(WORK.map((email) => ({ email, everLinked: false })));
    expect(linkableOwnEmails([...WORK, ...OTHER].map(authuser), noToken)).toEqual(WORK);
  });

  it('is a copy target on a work domain only', () => {
    expect(copyTargetEmails([...WORK, ...OTHER].map(authuser), '', noToken)).toEqual(WORK);
  });
});

describe('an own account with a token', () => {
  const linked = () => true;

  it.each(OTHER)('keeps %s working', (email) => {
    expect(linkableOwnEmails([authuser(email)], linked)).toEqual([email]);
    expect(copyTargetEmails([authuser(email)], '', linked)).toEqual([email]);
    expect(banner([email], linked, true)).toEqual([{ email, everLinked: true }]);
  });
});

describe('copyTargetEmails', () => {
  const profiles = [
    authuser('luca@abovomaxlead.nl'),
    delegated('projectteam@media.nl'),
    delegated('shared@elsewhere.example'),
    delegated('team@gmail.com'),
  ];

  it('offers a delegated mailbox of any domain, in sidebar order', () => {
    expect(copyTargetEmails(profiles, '', noToken)).toEqual(profiles.map((p) => p.email));
  });

  it('leaves out the mailbox the drag came from', () => {
    expect(copyTargetEmails(profiles, 'projectteam@media.nl', noToken)).toEqual([
      'luca@abovomaxlead.nl',
      'shared@elsewhere.example',
      'team@gmail.com',
    ]);
  });

  it('has no link of its own to ask for a delegated mailbox', () => {
    expect(linkableOwnEmails([delegated('info@abovomaxlead.nl')], noToken)).toEqual([]);
  });
});
