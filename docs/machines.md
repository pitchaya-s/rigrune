# Remote machines

RigRune calls the CLI on the destination through OpenSSH. The remote user owns the library, deployment paths and sign-ins there.

## Connect a laptop

Install matching RigRune builds on both machines. Create an OpenSSH alias such as `lab` in your local SSH configuration. Confirm that the alias reaches the intended host and that a non-interactive shell can find RigRune.

```bash
ssh lab 'rigrune --version'
```

Open **Settings → Machines → Add machine** and enter the alias. Alternatively, register it from the terminal.

```bash
rigrune machine add lab
rigrune machine status lab
rigrune --ssh lab list
```

![Add machine dialog with the example SSH alias staging](assets/machines-light.png#only-light){ .preview loading=lazy }
![Add machine dialog with the example SSH alias staging](assets/machines-dark.png#only-dark){ .preview loading=lazy }

Enter the alias alone, such as `staging` here or `lab` in the commands above. Put custom ports, usernames and identity files in your OpenSSH configuration.

RigRune remembers the installation identity. If it changes, check the host, account and installation before replacing the registration. Removing a registration with `rigrune machine remove lab` leaves the remote files in place.

## Compare libraries

Connect the second machine in **Deploy & sync → Compare** and select **Compare now**. If both copies changed since the previous comparison, inspect the conflicting versions before merging.

```bash
rigrune compare lab --differences
rigrune machine cache lab
rigrune machine offline lab
```

The cached summary is a snapshot. Reconnect for current data and writes.

## Transfer a collection

Export a portable collection to a private file. Inspect it locally for credentials, private URLs and machine-specific paths before sending it elsewhere.

```bash
umask 077
rigrune pack Frontend > frontend.json
```

Preview the merge on the other machine. Read its proposed changes, then repeat with the review token and the identical file.

```bash
rigrune --ssh lab merge Frontend < frontend.json
rigrune --ssh lab merge Frontend --apply REVIEW_TOKEN < frontend.json
rigrune --ssh lab list --group Frontend
```

[Deploy](deploy.md) the collection on the destination separately. For browser approval on one laptop and sign-in on another, see [remote login](accounts.md#sign-in-over-ssh).
