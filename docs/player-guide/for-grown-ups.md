# For grown-ups

This page is for the grown-up who sets up Axe'n'Stax on a computer that children use. It says what leaves the computer, what other players can see, what the controls do, what a child on that computer is refused and why, and where the controls stop.

The controls are for the grown-up who sets them up. They are not a promise that a child is safe, and the game does not ask whether anyone is a child. It asks who signed what.

These controls are in the desktop app only. The web version is an anonymous, offline sandbox: it has no sign-in, no chat and no way to join anyone's world.

## What leaves this computer

- **Nothing goes to Axe'n'Stax.** There is no account with us, no analytics, no age or date of birth, and no feedback channel. We run no server that receives anyone's play.
- **Your identity key goes to the hosts you join.** When you join a world, the game signs a short message with your Signet persona, and the host sees your public key (an `npub`) and the name your persona shows. That is how a host knows who you are.
- **Setting up an online game by contact** sends a short encrypted message between you and your friend over the relays on your own "Your relays" list. The relays carry that set-up and nothing else. The game itself runs directly between the two computers. Riding the railway to a friend's world is the same kind of join.
- **A Plan file saved "with my name"** carries a statement signed by the player's persona, so whoever opens the file sees who drew it (by the name they have for that persona, or the start of its public key). A plain Plan file carries no name. Only an admin's yes lets a player put their name on a file.
- **Letters stay on the host's computer.** A letter is a row in that world's folder naming the person it lets in. It is not sent anywhere and is not copied when the world is saved to a file.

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
- **Each step up is its own line, off until an admin switches it on, once or always.** Three lines work now: play on the local network; putting a name on a Plan that leaves a world (the player's **Save to file with my name**, see [Taking a Copy of a Plan](plan-copies.md#your-name-on-a-plan-file)); and travel and letters beyond contacts (today this lets the player write **letters**, 30-day passes into one of their worlds for someone who isn't their contact, see [The railway between worlds](the-railway.md#letters)). On a computer with no admin the last two cannot be given at all. Nothing opens everything at once.
- **An admin can turn things off, for one player or for the whole computer.** These work now: play in other people's worlds, host for others, sending Plans out to files (which stops saving a world to a file), typed chat, the Grown-up panel, railway travel and bringing Plans in from files. Guests are kept, but nothing reads that limit yet. A limit can only turn something off.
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

The admin controls are on a page in **Settings**, in a "Grown-ups" section near the end (after "Your relays"). Press **Open the grown-ups page**; **Back** returns to Settings. The desktop app only.

**Pairing the signer.** The page works over a pairing of its own, scanned by QR code. It shows in Signet as "Axe'n'Stax permissions" and never signs anyone in. Disconnecting it stops new changes only; to withdraw a change that is already made, use **Revoke**. The page repeats one piece of advice: if you set your signer to always allow this pairing, every request made on this machine is approved without asking you, so choose "ask me each time" unless you are the only person who uses the computer.

**Claiming the computer.** On a computer with no admin, the first sign-in after this build asks once, "Set up grown-up controls on this computer?", with **Set up** (it opens the page) and **Not now**. It never blocks play, and it is never asked on a computer that already has an admin or of a guest seat. On the page, "Who looks after this copy of the game?" has **I do** and **Not now**, and a tick box, "Ask on my phone each time I play here".

**Every change is checked before it is signed.** Nothing reaches your phone until you press **Sign on my phone**. The panel "Check this before you sign" shows what the record says, who signs it, how long it lasts (a permission or a yes lasts until you withdraw it, or, for a permission given "once", until the game closes), and a four-word check phrase. Your signer should show the same four words. If it shows different words, or you can't see this screen, say no on your phone. A name that looks like another you know is called out here too.

**What the page lets you do.**
- Add and remove admins (never the last one), and see who they are.
- Say yes to a player's request to play on this computer, and say yes to a friend they may play with. A player who is refused at sign-in can press **Ask**; the request waits on the page under "Waiting for a yes" until you say yes or no.
- Turn on each permission, one line at a time: putting a name on Plans that leave a world, travel and letters beyond contacts, and play on the local network for the whole computer. Each can be **Once** (until the game closes) or **Always**. Nothing opens everything at once.
- Turn things off, for one player or for everyone on the computer: playing in other people's worlds, hosting for others, railway travel, bringing Plans in from files, sending Plans out to files, typed chat, and the Grown-up panel. "Guests" can be off, local game only, or local game and what their own permissions allow.
- Ask for [copies of a player's world chat](chat-and-commands.md). This includes what they say and hear, along with the text they save on [signs and in books](books-and-signs.md). Unsaved drafts stay private. The player's chat panel shows a notice while copying is on. The game encrypts copies for you and sends them over your own relays. Some copies may never reach you, especially if a connection fails or the game closes.
- See who has a yes and which permissions are on, each with **Revoke**. A revoke ends that permission however it was given: if a permission was turned on both once and always, revoking either ends both.
- Switch "New contacts need my yes" off (it is on by default).

The page has no line for chat with people who are not contacts. If the old Signet contacts list could not be read, the page says hosting is stopped for that reason and an admin can clear it there. If the admin records themselves cannot be read, everyone is held to the tightest settings and the page says so.

**When a refused player asks.** On the sign-in screen, a player who needs a yes sees their own key, short and in full to copy, and the line "Check this key with the player before you say yes." The game cannot tell you who the person behind a key is; checking is for you to do before you say yes.

**If this computer hosts a world.** The hosting panel in the pause menu lists sign-in, the allow and block lists, the chat level, and how many different deeds make a guest of a place. The host can make chat stricter there and never looser. Who can join otherwise follows the host's contacts, blocks and, on an administered computer, its rules.

## See also

- [The Tally](the-tally.md), the grown-ups' panel that shows what was made and how alive the world is.
- [Play with a friend online](play-with-a-friend-online.md).
- [Chat & Commands](chat-and-commands.md).
