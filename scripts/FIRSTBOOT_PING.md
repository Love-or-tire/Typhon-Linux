# First-boot install ping

The survey can only count USB flashes. To count **real installs** (VM or physical machine)
the image has to report its first boot once.

## Add to the image build

```sh
sudo install -m 755 scripts/typhon-firstboot-ping.sh /usr/local/bin/typhon-firstboot-ping.sh
sudo install -m 644 scripts/typhon-firstboot-ping.service /etc/systemd/system/typhon-firstboot-ping.service
sudo systemctl enable typhon-firstboot-ping.service
```

The service runs once, posts `{event: booted, machineId, host, model}` to the survey relay,
then writes `/var/lib/typhon/firstboot-ping.done` so it never reports again.
Stats count unique machine IDs, so reinstalling on the same machine is not double counted.

## Test without rebooting

```sh
sudo rm -f /var/lib/typhon/firstboot-ping.done
sudo /usr/local/bin/typhon-firstboot-ping.sh
```