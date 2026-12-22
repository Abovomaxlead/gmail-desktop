// Which accounts need a Gmail link made, in renderer/lib so main, the preload bridge and the
// notice all read one declaration.
//
// Being on the list means moving mail needs a consent for this account. Whether it was ever
// connected travels along, only so the notice can word it truthfully.


//===========================
// Types
//===========================

export interface ReconnectAccount {
  email: string;
  /** False for an account no token was ever stored for */
  everLinked: boolean;
}
