# Protocol research credits

The commands in [the SM809 protocol notes](protocol.md) were verified on a wired SM809. These projects and reports informed the investigation:

- Salahmak’s [holtek-a09f-config](https://github.com/salahmak/holtek-a09f-config) documents framing for related Holtek firmware and provided the starting point for testing the selector and select command.
- JConradoN’s [PCYes Argus protocol notes](https://github.com/JConradoN/pcyes-argus-mouse-linux/blob/c102c7b28da54be67bd0173009a618afe6efccae/docs/PROTOCOLO_ARGUS.md) corroborated the eight-byte USB feature-report transport and the transform structure. The Argus uses its own key.
- Device reports provided context for other mice in this family. [OpenMouse #394](https://github.com/OpenMouse-Project/openmouse/issues/394), [libratbag #1740](https://github.com/libratbag/libratbag/issues/1740), [libratbag #1375](https://github.com/libratbag/libratbag/issues/1375), [libratbag #1905](https://github.com/libratbag/libratbag/issues/1905), [OpenRGB #3721](https://gitlab.com/CalcProgrammer1/OpenRGB/-/issues/3721), [OpenRGB #1393](https://gitlab.com/CalcProgrammer1/OpenRGB/-/issues/1393)

The Rust protocol code was implemented from the documented packet format and verified SM809 vectors. The repository includes the project’s original icon artwork and screenshots cropped to the application window. Bundled fonts come from egui, and Windows supplies Segoe UI at runtime.
