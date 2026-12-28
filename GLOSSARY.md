# TailCloud

TailCloud is a self-hosted personal cloud on Tailscale: a Host shares folders with its Tailnet, and Share Links let people outside the Tailnet reach chosen files and folders.

## Language

**Tailnet**:
A private network of **Devices** connected by Tailscale; the boundary for access without a link.
_Avoid_: network, VPN, LAN

Tailscale's own terms ("node", "peer", "machine") appear where they name Tailscale APIs or policy concepts; the product vocabulary above governs user-facing text.

**Device**:
A computer or phone with TailCloud installed.
_Avoid_: node, peer, machine

**Host**:
A **Device** that shares at least one **Shared Folder** with its **Tailnet**.
_Avoid_: server, share host, cloud

**Host Owner**:
The person who runs a **Host** and chooses its **Shared Folders**.
_Avoid_: user, admin, account

**Client**:
A **Device** using another **Host**'s **Shared Folders**; one **Device** can be both a **Host** and a **Client**.
_Avoid_: viewer, peer

**Shared Folder**:
A folder on a **Host** that member-owned **Devices** on the **Tailnet** can read and write over Taildrive, subject to tailnet policy grants.
_Avoid_: attached folder, drive, share, library

**Shared Folder ID**:
The **Host**'s collision-resolved sanitised Taildrive share name, used as `<share>` in the Taildrive path and as the identifier in the 47800 Link Request API. Identical to that share name, not a DB id, path or hash; stable across app restarts while the share exists, changing only on rename or remove and reattach.

**Share Link**:
A secret URL that lets a **Recipient** reach a file or folder inside a **Shared Folder** from outside the **Tailnet**.
_Avoid_: link, share, URL

**Download Link**:
A **Share Link** that lets its **Recipient** download the chosen file or folder.
_Avoid_: share URL

**Drop Link**:
A **Share Link** that only lets its **Recipient** upload files into a folder on the **Host**.
_Avoid_: upload link, request link

**Recipient**:
A person outside the **Tailnet** who opens a **Share Link**.
_Avoid_: guest, visitor, external user

**Link Request**:
A **Client**'s request for a **Share Link**, granted immediately when it fits the link permissions the **Host Owner** set for the **Shared Folder** in advance.
_Avoid_: share request, link ask
