# For grown-ups

This page is for the grown-up who sets up Axe'n'Stax on a computer that children use. It says what leaves the computer, what other players can see, what the controls do, what a child on that computer is refused and why, and where the controls stop.

The controls are for the grown-up who sets them up. They are not a promise that a child is safe, and the game does not ask whether anyone is a child. It asks who signed what.

These controls are in the desktop app only. The web version is an anonymous, offline sandbox: it has no sign-in and no chat.

## What leaves this computer

- **Nothing goes to Axe'n'Stax.** There is no account with us, no analytics, no age or date of birth, and no feedback channel. We run no server that receives anyone's play.
- **Your identity key goes to the hosts you join.** When you join a world, the game signs a short message with your Signet persona, and the host sees your public key (an `npub`) and the name your persona shows. That is how a host knows who you are.
- **Setting up an online game by contact** sends a short encrypted message between you and your friend over the relays on your own "Your relays" list. The relays carry that set-up and nothing else. The game itself runs directly between the two computers.

## What other players in a world can see

- Your persona's name, and your public key if they open the player list.
- What you do in that world: where you are, what you build, and the typed chat you send, if chat is on for you.
- The person who hosts a world holds that world's files, including what you built in it.

Typed chat only ever gets tighter, never looser, from the controls on this page.

## What the controls do

Once one grown-up has claimed the computer, it is an **administered** computer.

- **An admin** is a Signet persona that signed a claim saying it looks after Axe'n'Stax on this computer. More than one grown-up can be an admin.
- **Everything an admin changes is signed.** There is no PIN. Each change is a record signed over a separate permissions pairing, scanned by QR code, and each record carries a four-word check phrase that is also in what the signer is asked to sign.
- **A new persona cannot sign in until an admin says yes.** On an administered computer, sign-in is by QR code only.
- **A player who is not an admin plays online only with contacts an admin has approved**, one at a time. The "New contacts need my yes" switch is itself a signed record and is on by default.
- **Each step up is its own line, off until an admin switches it on.** Play on the local network works now. Two more lines, putting a name on a Plan that leaves a world and travel and letters beyond contacts, are kept, but the features they open arrive later. Nothing opens everything at once.
- **An admin can turn things off, for one player or for the whole computer.** These work now: play in other people's worlds, host for others, sending Plans out to files (which stops saving a world to a file), typed chat, and the Grown-up panel. Railway travel, bringing Plans in from files and guests are kept, but nothing reads them yet. A limit can only turn something off.
- **A change takes effect at once.** If an admin revokes a grant, withdraws an approval or turns something off, a visit that the change no longer allows ends, and a world the player may no longer host stops letting visitors in.
- **An admin's record can say "ask on my phone each time".** The game then ends that admin's session when it closes, so the next person to sit down is not the admin.
- **Chat with people who are not contacts has no admin line yet.** The game builds the capability but does not offer it.
- **A name that looks like a known one is called out.** If a persona's name matches a name you know under a different key, the game says "A different person from the <name> you know" and shows the short key.

If you lose your signer, whoever administers this computer can reset the game's admin.

## What a child on an administered computer is refused, and why

A player who is not an admin sees these lines. They are plain on purpose.

| What the player is told | Why |
|---|---|
| "An admin of this computer needs to say yes first" | A new persona has not been approved on this computer. |
| "An admin of this computer needs to say yes to this friend first." | The friend is a contact, but no admin has approved them yet. |
| "An admin of this computer needs to turn this on" | The way in (a room code, an address typed in without a named host, or a Keep) is one where the game cannot tell who is hosting. See below. |
| "You can join this world once its host is one of your friends." | The host is not one of the player's approved contacts. |
| "An admin of this computer has turned off playing in other people's worlds." | The admin switched that limit on. |
| "An admin of this computer has turned off hosting for others." | The admin switched that limit on. |
| "An admin of this computer has turned off sending Plans out to files." | The admin switched that limit on. It stops saving a world to a file. |
| "Typed chat is turned off for you on this computer." | The admin switched the typed-chat limit on. |
| "Chat is off while someone who isn't signed in is playing on this screen." | A seat with no persona has no chat, so the screen takes its tightest seat. |
| "An admin of this computer has turned the Grown-up panel off." | The admin switched that limit on. |
| "A grown-up on this computer changed who you can play with." | An admin changed a setting while the player was visiting a world. The visit ends. |
| "Someone else answered on your friend's computer, so you didn't join." | The computer that answered was not the friend the player called. |
| "This computer's admin settings can't be read just now, so you're signed out until they are fixed." | The game could not read the household files, so it treats everything as off until they are fixed. |

Play on the local network is a line for the whole computer. Where it is off, a world on this computer still shows on the network, but its local door lets nobody in.

## Where the controls stop

- **No join proves who is hosting yet.** The game cannot yet prove that the computer on the other end is the one your friend runs. Because of that, on an administered computer a player who is not an admin is refused any join where the game has no way to tell who is hosting: a room code, an address typed in without a named host, or a Keep. A contact or an invite join names a persona, and that persona must be one of the player's approved contacts. The game does not check beyond that.

## In the game

The admin controls are on a page in **Settings**, beside sign-in. (the page lands with G4a)

What the page offers is not described here until it is built: claiming the computer, adding and removing admins, approving people and contacts, the steps up, revoking, the limits, and the advice to choose "ask me each time" on the signer.

## See also

- [The Tally](the-tally.md), the grown-ups' panel that shows what was made and how alive the world is.
- [Play with a friend online](play-with-a-friend-online.md).
- [Chat & Commands](chat-and-commands.md).
