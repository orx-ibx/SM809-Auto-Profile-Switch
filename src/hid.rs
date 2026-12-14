use crate::protocol::{FeatureReports, REPORT_SIZE};
use std::{io, mem::size_of, ptr::null};
use windows_sys::{
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
        Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    },
    core::GUID,
};

pub fn interface_guid() -> GUID {
    let mut guid = GUID::default();
    unsafe { HidD_GetHidGuid(&mut guid) };
    guid
}

pub fn target_path(path: &[u16]) -> bool {
    let path = String::from_utf16_lossy(path).to_ascii_lowercase();
    path.contains("vid_04d9&pid_a09f&mi_02")
}

pub fn os_error(operation: &str) -> String {
    format!("{operation}: {}", io::Error::last_os_error())
}

pub struct Device(HANDLE);

impl Drop for Device {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub enum Discovery {
    Absent,
    Found(Device),
}

impl Device {
    fn open(path: &[u16], access: u32) -> Result<Self, String> {
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(os_error("Open SM809 configuration interface"));
        }
        Ok(Self(handle))
    }

    fn capabilities(&self) -> Result<HIDP_CAPS, String> {
        let mut data = PHIDP_PREPARSED_DATA::default();
        if !unsafe { HidD_GetPreparsedData(self.0, &mut data) } {
            return Err(os_error("HidD_GetPreparsedData"));
        }
        let mut caps = HIDP_CAPS::default();
        let result = unsafe { HidP_GetCaps(data, &mut caps) };
        unsafe { HidD_FreePreparsedData(data) };
        if result != HIDP_STATUS_SUCCESS {
            return Err(format!("HidP_GetCaps failed ({result:#010X})"));
        }
        Ok(caps)
    }

    fn validate_fingerprint(&self, caps: HIDP_CAPS) -> Result<(), String> {
        let mut attributes = HIDD_ATTRIBUTES {
            Size: size_of::<HIDD_ATTRIBUTES>() as u32,
            ..Default::default()
        };
        if !unsafe { HidD_GetAttributes(self.0, &mut attributes) } {
            return Err(os_error("HidD_GetAttributes"));
        }
        let mut manufacturer = [0u16; 128];
        let mut product = [0u16; 128];
        if !unsafe {
            HidD_GetManufacturerString(self.0, manufacturer.as_mut_ptr().cast(), 256)
                && HidD_GetProductString(self.0, product.as_mut_ptr().cast(), 256)
        } {
            return Err(os_error("Read HID manufacturer and product strings"));
        }
        let signature = (
            attributes.VendorID,
            attributes.ProductID,
            attributes.VersionNumber,
            caps.FeatureReportByteLength,
            caps.OutputReportByteLength,
            caps.InputReportByteLength,
        );
        if signature != (0x04D9, 0xA09F, 0x0301, 9, 33, 0)
            || utf16z(&manufacturer) != "E-Signal"
            || utf16z(&product) != "USB Gaming Mouse"
        {
            return Err(format!(
                "Unexpected SM809 fingerprint: {signature:X?}, {} / {}",
                utf16z(&manufacturer),
                utf16z(&product)
            ));
        }
        Ok(())
    }

    pub fn discover() -> Result<Discovery, String> {
        let guid = interface_guid();
        let mut buffer = Vec::new();
        // PnP may change the list between the size and fill calls.
        for attempt in 0..2 {
            let mut size = 0;
            let result = unsafe {
                CM_Get_Device_Interface_List_SizeW(
                    &mut size,
                    &guid,
                    null(),
                    CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
                )
            };
            if result != CR_SUCCESS {
                return Err(format!(
                    "Size HID interface list failed (CONFIGRET {result:#X})"
                ));
            }
            if size <= 1 {
                return Ok(Discovery::Absent);
            }
            buffer.resize(size as usize, 0);
            let result = unsafe {
                CM_Get_Device_Interface_ListW(
                    &guid,
                    null(),
                    buffer.as_mut_ptr(),
                    size,
                    CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
                )
            };
            match result {
                CR_SUCCESS => break,
                CR_BUFFER_SMALL if attempt == 0 => continue,
                _ => {
                    return Err(format!(
                        "Read HID interface list failed (CONFIGRET {result:#X})"
                    ));
                }
            }
        }

        let mut collection = None;
        for path in buffer
            .split_inclusive(|&unit| unit == 0)
            .take_while(|path| path.len() > 1)
        {
            if !target_path(path) {
                continue;
            }
            let device = Self::open(path, 0)?;
            let caps = device.capabilities()?;
            if (caps.UsagePage, caps.Usage) != (0xFF00, 0xFF00) {
                continue;
            }
            if collection.replace(path).is_some() {
                return Err(
                    "Multiple SM809 configuration collections found. Connect one mouse.".into(),
                );
            }
            device.validate_fingerprint(caps)?;
        }
        let Some(path) = collection else {
            return Ok(Discovery::Absent);
        };
        let device = Self::open(path, GENERIC_READ | GENERIC_WRITE)?;
        let caps = device.capabilities()?;
        if (caps.UsagePage, caps.Usage) != (0xFF00, 0xFF00) {
            return Err("SM809 usage changed while opening the interface.".into());
        }
        device.validate_fingerprint(caps)?;
        Ok(Discovery::Found(device))
    }
}

impl FeatureReports for Device {
    fn send(&mut self, report: &[u8; REPORT_SIZE]) -> Result<(), String> {
        if unsafe { HidD_SetFeature(self.0, report.as_ptr().cast(), REPORT_SIZE as u32) } {
            Ok(())
        } else {
            Err(os_error("HidD_SetFeature"))
        }
    }

    fn receive(&mut self) -> Result<[u8; REPORT_SIZE], String> {
        let mut report = [0; REPORT_SIZE];
        if unsafe { HidD_GetFeature(self.0, report.as_mut_ptr().cast(), REPORT_SIZE as u32) } {
            Ok(report)
        } else {
            Err(os_error("HidD_GetFeature"))
        }
    }
}

pub fn utf16z(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}
