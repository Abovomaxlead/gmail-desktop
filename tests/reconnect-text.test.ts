// The reconnect notice's wording. It cannot be dismissed, so a sentence that is not
// true stays on screen until the next release.

import { describe, it, expect } from 'vitest';
import { reconnectHeading } from '../renderer/app/reconnect-text';

const expired = (email: string) => ({ email, everLinked: true });
const never = (email: string) => ({ email, everLinked: false });

describe('reconnectHeading', () => {
  it('says the connection expired when that is what happened', () => {
    const h = reconnectHeading([expired('a@x.nl')]);
    expect(h.title).toBe('Verbinding met Gmail verlopen');
    expect(h.sub).toContain('verplaatsen');
  });

  it('scales to more than one account without changing what it claims', () => {
    const h = reconnectHeading([expired('a@x.nl'), expired('b@x.nl')]);
    expect(h.title).toBe('2 accounts opnieuw verbinden');
    expect(h.sub).toContain('verplaatst');
  });

  // A fresh install: nothing has expired and there is nothing to connect "again"
  it('claims no lost connection for accounts that never had one', () => {
    for (const list of [[never('a@x.nl')], [never('a@x.nl'), never('b@x.nl')], [never('a@x.nl'), expired('b@x.nl')]]) {
      const { title, sub } = reconnectHeading(list);
      expect(`${title} ${sub}`).not.toMatch(/verlopen|opnieuw/);
    }
    expect(reconnectHeading([never('a@x.nl')]).title).toBe('Verbind je account met Gmail');
  });

  // The card is drawn from whatever the list says, so a heading for nobody would be a claim
  // about an account that is not there.
  it('says nothing at all when there is no account yet', () => {
    expect(reconnectHeading([])).toEqual({ title: '', sub: '' });
  });
});
