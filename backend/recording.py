"""Save raw packets to a file and read them back, so we can work on the
dashboard without the PS5 turned on.

File format: a short header line, then for each packet:
  8 bytes time (seconds since start, double) + 2 bytes length + the packet.
Packets are stored still encrypted, exactly as the PS5 sent them.
"""
import struct

HEADER = b"MANZANITOS-GT7-REC v1\n"


class Recorder:
    def __init__(self, path):
        self.file = open(path, "wb")
        self.file.write(HEADER)
        self.count = 0

    def add(self, seconds, data):
        self.file.write(struct.pack("<dH", seconds, len(data)) + data)
        self.count += 1

    def close(self):
        self.file.close()


def read_packets(path):
    """Yields (seconds, raw_packet) for every packet in a recording."""
    with open(path, "rb") as f:
        if f.readline() != HEADER:
            raise ValueError(f"{path} is not a Manzanitos recording")
        while True:
            head = f.read(10)
            if len(head) < 10:
                return
            seconds, length = struct.unpack("<dH", head)
            yield seconds, f.read(length)
