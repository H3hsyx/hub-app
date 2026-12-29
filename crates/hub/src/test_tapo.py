"""Offline test of the complete stdin protocol, including authentication errors."""
import asyncio
import contextlib
import io
import unittest
from unittest.mock import patch, AsyncMock, Mock
from pathlib import Path
import runpy

adapter = runpy.run_path(str(Path(__file__).with_name("tapo.py")))


class Strip:
    model = "L900-10(EU)"
    brightness = 32
    hsv = (240, 100, 32)
    is_on = False

    def __init__(self):
        self.modules = {"Light": self}
        self.disconnect = AsyncMock()
        self.update = AsyncMock()

    async def turn_on(self):
        self.is_on = True

    async def turn_off(self):
        self.is_on = False

    async def set_hsv(self, h, s, b):
        self.hsv = h, s, b
        self.brightness = b

    async def set_brightness(self, b):
        self.brightness = b


class Protocol(unittest.TestCase):
    def setUp(self):
        self.strip = Strip()
        self.discover_single = AsyncMock(return_value=self.strip)
        self.Light = "Light"

    def run_commands(self, commands, host="10.0.0.42"):
        stream = io.BytesIO(f"{host}\nuser\nexample\n{commands}\n".encode())
        output = io.StringIO()
        with patch("sys.stdin", io.TextIOWrapper(stream)), contextlib.redirect_stdout(output):
            # The fake device never suspends. Avoid creating a Windows loopback
            # socket just to drive its synchronous test doubles.
            with (patch.object(asyncio, "timeout", return_value=contextlib.nullcontext()),
                  patch.object(asyncio, "wait_for", side_effect=lambda operation, _: operation, new_callable=Mock)):
                with self.assertRaises(StopIteration):
                    adapter["serve"](self, self, PermissionError).send(None)
        return output.getvalue().splitlines()

    def test_controls(self):
        result = self.run_commands("read\non\nlevel 60\nhsv 266 94 85\noff")
        self.assertEqual(result, ["ok 0 32 240 100", "ok 1 32 240 100", "ok 1 60 240 100",
                                  "ok 1 85 266 94", "ok 0 85 266 94"])
        self.strip.disconnect.assert_awaited_once()
        self.discover_single.assert_awaited_once()

    def test_color_while_off(self):
        self.assertEqual(self.run_commands("hsv 266 94 85"), ["ok 1 85 266 94"])

    def test_bad_color_does_not_turn_on(self):
        self.assertEqual(self.run_commands("hsv 366 94 85"), ["offline eclairage ValueError"])
        self.assertFalse(self.strip.is_on)

    def test_wrong_device(self):
        self.strip.model = "P110"
        self.assertEqual(self.run_commands("on"), ["model"])
        self.assertFalse(self.strip.is_on)

    def test_direct_on_discovery_timeout(self):
        self.discover_single.side_effect = TimeoutError()
        connect = AsyncMock(return_value=self.strip)
        with patch.dict(adapter["serve"].__globals__, direct=connect):
            self.assertEqual(self.run_commands("read"), ["ok 0 32 240 100"])
        connect.assert_awaited_once_with("10.0.0.42", "user", "example")
        self.assertFalse(self.strip.is_on)

    def test_no_sensitive_error_details(self):
        self.discover_single.side_effect = TimeoutError()
        connect = AsyncMock(side_effect=ConnectionError("private details"))
        with patch.dict(adapter["serve"].__globals__, direct=connect):
            self.assertEqual(self.run_commands("read"), ["offline connexion_directe ConnectionError"])

    def test_unsupported_encryption(self):
        class UnsupportedEncryptionError(Exception):
            pass
        self.discover_single.side_effect = UnsupportedEncryptionError()
        with patch.dict(adapter["serve"].__globals__, direct=AsyncMock()) as env:
            self.assertEqual(self.run_commands("read"), ["offline decouverte UnsupportedEncryptionError"])
            env["direct"].assert_not_awaited()

    def test_bad_password(self):
        self.strip.update.side_effect = PermissionError("example")
        self.assertEqual(self.run_commands("read"), ["auth"])

    def test_host(self):
        self.assertEqual(self.run_commands("read", "127.0.0.1"), ["setup"])
        self.discover_single.assert_not_awaited()


if __name__ == "__main__":
    unittest.main()
