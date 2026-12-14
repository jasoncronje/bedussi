"""Generate an unrouted replacement module with KiCad 10 Python."""
from pathlib import Path

import pcbnew

HERE = Path(__file__).resolve().parent
LIB = Path.home() / "Applications/KiCad.app/Contents/SharedSupport/footprints"
WIDTH, HEIGHT = 67.6, 38.0
mm = pcbnew.FromMM

# WROOM land numbers, NOT GPIO numbers. Leave the octal PSRAM and
# strap pins free except GPIO0. Directions are from the ESP32.
MODULE = {
    1: "GND", 2: "+3V3", 3: "ESP_EN",
    4: "THERMAL_RX", 5: "THERMAL_TX", 6: "SENSOR_RX", 7: "SENSOR_TX",
    8: "I2C1_SDA", 9: "I2C1_SCL", 10: "STM32_BOOT0", 11: "STM32_NRST",
    12: "SENS_PWR", 13: "USB_D-", 14: "USB_D+",
    17: "SD_D0", 18: "SD_D1", 19: "SD_D2", 20: "SD_D3",
    21: "SD_CMD", 22: "SD_CLK", 23: "EEWP", 24: "PAIR_N",
    27: "ESP_BOOT_N", 31: "KEY_ROW0", 32: "KEY_ROW1", 33: "KEY_COL0",
    36: "DEBUG_RX", 37: "DEBUG_TX", 40: "GND", 41: "GND",
}


def point(x, y):
    """Millimeters from the upper left, positive y down."""
    return pcbnew.VECTOR2I(mm(60 + x), mm(60 + y))


def label(board, message, x, y, size=0.8, back=False):
    text = pcbnew.PCB_TEXT(board)
    text.SetText(message)
    text.SetPosition(point(x, y))
    text.SetLayer(pcbnew.B_SilkS if back else pcbnew.F_SilkS)
    text.SetMirrored(back)
    text.SetTextSize(pcbnew.VECTOR2I(mm(size), mm(size)))
    text.SetTextThickness(mm(0.15))
    board.Add(text)


def main():
    board = pcbnew.BOARD()
    board.SetCopperLayerCount(4)
    board.GetDesignSettings().SetBoardThickness(mm(1))
    nets = {}

    def place(ref, value, library, part, x, y, pins, angle=0):
        fp = pcbnew.FootprintLoad(str(LIB / (library + ".pretty")), part)
        fp.SetFPID(pcbnew.LIB_ID(library, part))
        fp.SetReference(ref)
        fp.SetValue(value)
        fp.Reference().SetVisible(False)
        fp.Value().SetVisible(False)
        fp.SetOrientationDegrees(angle)
        fp.SetPosition(point(x, y))
        board.Add(fp)
        pin_names = {str(number): name for number, name in pins.items()}
        assigned = set()
        for pad in fp.Pads():
            number = pad.GetNumber()
            if number not in pin_names:
                continue
            name = pin_names[number]
            if name not in nets:
                nets[name] = pcbnew.NETINFO_ITEM(board, name)
                board.Add(nets[name])
            pad.SetNet(nets[name])
            assigned.add(number)
        assert assigned == set(pin_names), (ref, pin_names.keys() - assigned)
        return fp

    # The stock edge supplies the lower 25.4 mm, including both latch cuts.
    fingers = {n: f"TODO_J1_{n:03d}" for n in range(1, 201)}
    edge = place("J1", "DDR2 1.8V key", "Connector_PCBEdge",
                 "SODIMM-200_1.8V_Card_edge", 2.15, HEIGHT - 1.375, fingers)
    edge.SetLocked(True)
    assert edge.GetPadCount() == 200
    outline = [(0, HEIGHT - 25.4), (0, 0), (WIDTH, 0), (WIDTH, HEIGHT - 25.4)]
    for start, end in zip(outline, outline[1:]):
        line = pcbnew.PCB_SHAPE(board)
        line.SetShape(pcbnew.SHAPE_T_SEGMENT)
        line.SetLayer(pcbnew.Edge_Cuts)
        line.SetStart(point(*start))
        line.SetEnd(point(*end))
        line.SetWidth(mm(0.05))
        board.Add(line)

    # Antenna overhangs the top edge by 6 mm.
    place("U1", "ESP32-S3-WROOM-1-N16R8", "RF_Module", "ESP32-S3-WROOM-1",
          13, 6.75, MODULE)
    place("J2", "DM3AT-SF-PEJM5", "Connector_Card", "microSD_HC_Hirose_DM3AT-SF-PEJM5",
          56.6, 9, {1: "SD_D2", 2: "SD_D3", 3: "SD_CMD", 4: "+3V3",
                    5: "SD_CLK", 6: "GND", 7: "SD_D0", 8: "SD_D1", "SH": "GND"}, 180)
    usb = {"A5": "CC1", "B5": "CC2", "SH": "GND"}
    for row in "AB":
        for pin, name in {1: "GND", 4: "USB_VBUS", 6: "USB_CONN_D+",
                          7: "USB_CONN_D-", 9: "USB_VBUS", 12: "GND"}.items():
            usb[row + str(pin)] = name
    place("J3", "USB4105-GF-A", "Connector_USB", "USB_C_Receptacle_GCT_USB4105-xx-A_16P_TopMnt_Horizontal",
          42.65, 3.675, usb, 180)
    place("J4", "UART0", "Connector_PinHeader_2.54mm", "PinHeader_1x03_P2.54mm_Vertical",
          51, 26, {1: "GND", 2: "DEBUG_TX", 3: "DEBUG_RX"}, 90)
    place("U2", "AP2112K-3.3TRG1", "Package_TO_SOT_SMD", "SOT-23-5",
          33, 24, {1: "POWER_IN", 2: "GND", 3: "POWER_IN", 5: "+3V3"})
    for ref, name, net, x in [("SW1", "BOOT", "ESP_BOOT_N", 32),
                              ("SW2", "RESET", "ESP_EN", 41)]:
        place(ref, "B3U-1000P", "Button_Switch_SMD", "SW_SPST_B3U-1000P",
              x, 16, {1: net, 2: "GND"})
        label(board, name, x, 18.7)

    def resistor(n, value, a, b, x, y):
        place(f"R{n}", value, "Resistor_SMD", "R_0603_1608Metric", x, y, {1: a, 2: b})

    resistor(1, "5.1k", "CC1", "GND", 36, 10)
    resistor(2, "5.1k", "CC2", "GND", 46, 10)
    resistor(3, "22", "USB_D-", "USB_CONN_D-", 26, 10)
    resistor(4, "22", "USB_D+", "USB_CONN_D+", 26, 12)
    resistor(5, "10k", "ESP_EN", "+3V3", 7, 23)
    resistor(6, "10k", "ESP_BOOT_N", "+3V3", 26, 16)
    for i, net in enumerate(["SD_CMD", "SD_D0", "SD_D1", "SD_D2", "SD_D3"]):
        resistor(7 + i, "10k", net, "+3V3", 51 + 3 * i, 20)
    for n, value, net, x, y in [(1, "1u", "POWER_IN", 29, 24),
                                (2, "1u", "+3V3", 37, 24),
                                (3, "1u", "ESP_EN", 7, 25),
                                (4, "10u", "+3V3", 11, 23),
                                (5, "100n", "+3V3", 11, 25),
                                (6, "100n", "+3V3", 47, 12)]:
        place(f"C{n}", value, "Capacitor_SMD", "C_0603_1608Metric", x, y,
              {1: net, 2: "GND"})

    label(board, "G   TX  RX", 53.54, 23)
    label(board, "USB", 42.65, 10)
    label(board, "SDMMC", 61, 23)
    label(board, "3V3", 33, 27)
    label(board, "BEDUSSI   /   S3     PROBE PENDING", 34, 31, 1.1)
    label(board, "1", 2.15, 34)
    label(board, "BEDUSSI   /   S3     BOTTOM", 34, 14, 1.3, True)
    label(board, "J1   PINOUT UNKNOWN   /   DO NOT POWER", 34, 21, 1, True)
    label(board, "2", 2.45, 34, back=True)
    board.Save(str(HERE / "esp32-board.kicad_pcb"))


if __name__ == "__main__":
    main()
