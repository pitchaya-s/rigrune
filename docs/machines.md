# Remote machines

RigRune runs the CLI on another Linux or macOS machine through OpenSSH. The account you connect as owns the library, deployment paths and sign-ins there.

## Add a machine

Install RigRune on the other machine first. Then open **Settings → Machines → Add machine** and choose how to connect.

=== "Address"

    Use an address when you can already sign in to the machine over SSH with a key.

    Enter it as `build-server`, `dev@10.0.0.5` or `dev@build-server:2222`. A host from your SSH configuration works too. RigRune signs in with your SSH keys and reads your SSH configuration, so jump hosts and other settings still apply.

    On the first connection, RigRune shows the machine's host key fingerprint. Before you trust it, check that it matches what the machine reports:

    ```bash
    ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub
    ```

    If RigRune is missing there, or runs a different version, RigRune can install or update it over SSH with Cargo, to the version this computer runs. The machine needs a recent Rust toolchain for that. If it already runs a newer version, [update RigRune on this computer](install.md) instead.

    From the terminal:

    ```bash
    rigrune machine add dev@build-server:2222
    rigrune machine update build-server
    ```

    ![Add machine dialog with the example address dev@staging](assets/machines-light.png#only-light){ .preview loading=lazy }
    ![Add machine dialog with the example address dev@staging](assets/machines-dark.png#only-dark){ .preview loading=lazy }

=== "Pairing code"

    Use a pairing code when you can open a terminal on the other machine but haven't set up SSH keys. The machine still needs a running SSH server.

    On the other machine, run:

    ```bash
    rigrune pair
    ```

    Paste the code it prints into **Add machine → Pairing code**, or run `rigrune machine pair CODE` on this computer. A code works once, within ten minutes. It carries the machine's address and host key, so there's no fingerprint to check. If this computer should use another address, create the code with `rigrune pair --address HOST --port PORT`.

    Pairing adds a key to `~/.ssh/authorized_keys` on the other machine. The key can only run RigRune, and the code's key is replaced by one that never leaves this computer. Because the key can't run other commands, update RigRune on a paired machine yourself. To see or remove paired computers, run these on the other machine:

    ```bash
    rigrune pair --list
    rigrune pair --revoke ID
    ```

    ![Pairing code tab of the Add machine dialog](assets/pairing-light.png#only-light){ .preview loading=lazy }
    ![Pairing code tab of the Add machine dialog](assets/pairing-dark.png#only-dark){ .preview loading=lazy }

RigRune keeps each machine's address, host key and pairing key in its own data folder, not in `~/.ssh`. Use the machine's name with other commands:

```bash
rigrune machine status build-server
rigrune --ssh build-server list
```

RigRune remembers each machine's installation identity. If it changes, check the host, account and installation before adding the machine again. Forgetting a machine, or running `rigrune machine remove NAME`, deletes RigRune's settings for it and removes a paired machine's key from that machine. Files on the machine stay in place.

RigRune keeps the connection open for 10 minutes after you use it, and a machine only sends what changed in its library since last time. Keep RigRune up to date on both computers. Before 0.1.0-beta.7, each action sent the whole library again, which can take many seconds on a slow connection, and since 0.1.0-beta.10 the app doesn't have to wait for the other machine to read its library again.

## Compare libraries

To keep several computers the same over time, [sync them through Git](sync.md). **Compare machines** is for a one-time look at two machines.

Open **Deploy → Compare machines** and choose **Compare now**. RigRune reads both machines and lists the skills, MCP servers, agents, commands and hooks that differ. When several share a name, it matches the ones in the same place first, then the ones with the same contents.

- **Only on** one machine: choose **Copy to**, or select several and copy them together. You see every file first, and can pick a collection for them. The copies go into the other machine's library, and nothing is deployed.
- **Changed on** one machine, or **Different**: choose **Review** to see the lines that differ, pick which version to use, and replace the other one. **History** on that machine can undo it.
- **Changed on both** since the two last matched: replacing either copy loses its changes, so read the differences first.

RigRune doesn't replace MCP servers and hooks inside a settings file, or resources that are part of a deployment. It offers to add the other version to that machine's library instead. MCP servers with a key in their settings stay where they are. Those that [refer to an environment variable](deploy.md#servers-that-need-an-api-key) can be copied, and need the variable on the other machine too.

```bash
rigrune compare lab --differences
rigrune machine cache lab
rigrune machine offline lab
```

The cached summary is a snapshot. Reconnect for current data and writes.

## Transfer a collection

Export a portable collection to a private file. RigRune [takes out what looks like a secret](privacy.md#secrets) and says where. Read the file for private URLs and machine-specific paths before you send it elsewhere.

```bash
umask 077
rigrune pack Frontend > frontend.json
```

Merge it on the other machine. It shows the changes and asks first.

```bash
rigrune --ssh lab merge Frontend < frontend.json
rigrune --ssh lab list --group Frontend
```

[Deploy](deploy.md) the collection on the destination separately. For browser approval on one laptop and sign-in on another, see [remote login](accounts.md#sign-in-over-ssh).
