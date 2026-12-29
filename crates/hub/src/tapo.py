"""Local Tapo L900 adapter. No credentials in arguments, environment or logs."""
import asyncio
import contextlib
import ipaddress
import sys


def local(host):
    try:
        addr = ipaddress.IPv4Address(host)
        return any(addr in ipaddress.ip_network(net) for net in
                   ("10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"))
    except ValueError:
        return False


def l900(dev):
    info = getattr(dev, "discovery_info", None) or {}
    return str(info.get("device_model") or dev.model).upper().split("(")[0].strip() in {"L900", "L900-10"}


async def find(discover):
    devices = await discover.discover(discovery_timeout=4)
    try:
        for host, dev in devices.items():
            if local(host):
                with contextlib.suppress(Exception):
                    if l900(dev):
                        print(host)
    finally:
        await asyncio.gather(*(d.disconnect() for d in devices.values()), return_exceptions=True)


async def execute(dev, light, request):
    args = request.split()
    if args == ["on"]:
        await dev.turn_on()
    elif args == ["off"]:
        await dev.turn_off()
    elif len(args) == 2 and args[0] == "level" and 1 <= int(args[1]) <= 100:
        if not dev.is_on:
            await dev.turn_on()
        await light.set_brightness(int(args[1]))
    elif len(args) == 4 and args[0] == "hsv":
        h, s, v = map(int, args[1:])
        if not (0 <= h < 360 and 0 <= s <= 100 and 1 <= v <= 100):
            raise ValueError
        if not dev.is_on:
            await dev.turn_on()
        await light.set_hsv(h, s, v)
    elif args != ["read"]:
        raise ValueError
    await dev.update()
    h, s, _ = light.hsv
    return f"ok {int(dev.is_on)} {light.brightness} {h} {s}"


async def direct(host, user, password):
    from kasa import Device
    config = Device.Config.from_dict({
        "host": host, "timeout": 3,
        "credentials": {"username": user, "password": password},
        "connection_type": {"device_family": "SMART.TAPOBULB",
                            "encryption_type": "KLAP", "login_version": 2,
                            "https": False, "http_port": 80},
    })
    return await Device.connect(config=config)


async def serve(discover, module, auth_error, discovery_timeout=TimeoutError):
    incoming = sys.stdin.buffer
    host, user, password = (incoming.readline().decode("utf-8").rstrip("\r\n") for _ in range(3))
    if not local(host) or not user or not password:
        print("setup", flush=True)
        return
    dev = None
    try:
        for line in incoming:
            stage = "decouverte"
            try:
                async with asyncio.timeout(14):
                    if dev is None:
                        try:
                            dev = await discover.discover_single(
                                host, username=user, password=password, timeout=3, discovery_timeout=3)
                        except discovery_timeout:
                            dev = None
                        if dev is None:
                            stage = "connexion_directe"
                            dev = await direct(host, user, password)
                        else:
                            stage = "identification"
                            await dev.update()
                        stage = "modele"
                        if not l900(dev):
                            print("model", flush=True)
                            return
                    stage = "eclairage"
                    result = await execute(dev, dev.modules[module.Light], line.decode("ascii"))
            except auth_error:
                print("auth", flush=True)
                return
            except Exception as exc:
                print("offline", stage, type(exc).__name__, flush=True)
                return
            print(result, flush=True)
    finally:
        if dev is not None:
            with contextlib.suppress(Exception):
                await asyncio.wait_for(dev.disconnect(), 2)


async def main():
    from kasa import Discover, Module
    from kasa.exceptions import AuthenticationError, TimeoutError as DiscoveryTimeout
    if sys.argv[1:] == ["--find"]:
        await find(Discover)
    else:
        await serve(Discover, Module, AuthenticationError, DiscoveryTimeout)


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except ImportError:
        print("setup", flush=True)
    except Exception as exc:
        print("offline", "demarrage", type(exc).__name__, flush=True)
