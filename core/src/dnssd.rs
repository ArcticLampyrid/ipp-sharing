use crate::config::DeviceConfig;
use log::{error, info};
use std::thread;
use std::time::Duration;
use zeroconf::event_loop::TEventLoop;
use zeroconf::service::TMdnsService;
use zeroconf::txt_record::TTxtRecord;
use zeroconf::{MdnsService, ServiceType, TxtRecord};

/// Additional DNS-SD TXT record values advertised to clients (AirPrint / Mopria / IPP Everywhere).
#[derive(Clone, Debug, Default)]
pub struct DnssdTxt {
    pub urf: Option<String>,
    pub color: bool,
    pub duplex: bool,
    pub product: String,
    pub usb_mfg: String,
    pub usb_mdl: String,
    pub host: String,
    pub paper_max: String,
    pub kind: String,
    pub tls: bool,
}

pub fn serve_dnssd(device_config: &DeviceConfig, port: u16, type_name: &str, txt_info: &DnssdTxt) {
    let device_config = device_config.clone();
    let type_name = type_name.to_string();
    let txt_info = txt_info.clone();
    thread::spawn(move || {
        if let Err(e) = serve_dnssd_thread(&device_config, port, type_name.as_str(), &txt_info) {
            error!("Failed to serve DNS-SD for {}: {}", device_config.name, e);
        }
    });
}

fn serve_dnssd_thread(
    device_config: &DeviceConfig,
    port: u16,
    type_name: &str,
    txt_info: &DnssdTxt,
) -> anyhow::Result<()> {
    let sub_types = vec!["universal"];
    let service_type = ServiceType::with_sub_types(type_name, "tcp", sub_types)?;
    let mut service = MdnsService::new(service_type, port);
    let mut txt_record = TxtRecord::new();
    txt_record.insert("txtvers", "1")?;
    txt_record.insert("qtotal", "1")?;
    txt_record.insert(
        "rp",
        device_config
            .basepath
            .as_str()
            .strip_prefix('/')
            .unwrap_or(device_config.basepath.as_str()),
    )?;
    txt_record.insert("ty", device_config.make_and_model.as_str())?;
    txt_record.insert("priority", "0")?;
    let mut pdl = Vec::<&str>::new();
    if cfg!(any(feature = "winpdf", feature = "pdfium")) {
        pdl.push("application/pdf");
    }
    pdl.push("image/urf");
    pdl.push("image/pwg-raster");
    pdl.push("application/vnd.ms-xpsdocument");
    txt_record.insert("pdl", pdl.join(",").as_str())?;
    txt_record.insert("note", "")?;
    txt_record.insert("UUID", device_config.uuid.hyphenated().to_string().as_str())?;

    // TXT keys used by AirPrint / Mopria / IPP Everywhere clients for discovery.
    if let Some(urf) = txt_info.urf.as_deref().filter(|value| !value.is_empty()) {
        txt_record.insert("URF", urf)?;
    }
    txt_record.insert("Color", if txt_info.color { "T" } else { "F" })?;
    txt_record.insert("Duplex", if txt_info.duplex { "T" } else { "F" })?;
    if !txt_info.kind.is_empty() {
        txt_record.insert("Kind", txt_info.kind.as_str())?;
    }
    if !txt_info.paper_max.is_empty() {
        txt_record.insert("PaperMax", txt_info.paper_max.as_str())?;
    }
    if !txt_info.product.is_empty() {
        let product = format!("({})", txt_info.product);
        txt_record.insert("product", product.as_str())?;
    }
    if !txt_info.usb_mfg.is_empty() {
        txt_record.insert("usb_MFG", txt_info.usb_mfg.as_str())?;
    }
    if !txt_info.usb_mdl.is_empty() {
        txt_record.insert("usb_MDL", txt_info.usb_mdl.as_str())?;
    }
    if !txt_info.host.is_empty() {
        let scheme = if type_name == "ipps" { "https" } else { "http" };
        let basepath = device_config.basepath.trim_matches('/');
        let adminurl = format!("{}://{}/{}", scheme, txt_info.host, basepath);
        txt_record.insert("adminurl", adminurl.as_str())?;
    }
    if txt_info.tls {
        txt_record.insert("TLS", "1.2")?;
    }

    service.set_name(device_config.name.as_str());
    service.set_txt_record(txt_record);
    service.set_context(Box::new((
        type_name.to_string(),
        device_config.name.clone(),
    )));
    service.set_registered_callback(Box::new(|result, context| {
        let context = context.unwrap();
        let (type_name, device_name) = context.downcast_ref::<(String, String)>().unwrap();
        match result {
            Ok(_) => info!("DNS-SD registered for {} {}", type_name, device_name),
            Err(e) => error!(
                "Failed to register DNS-SD for {} {}: {}",
                type_name, device_name, e
            ),
        }
    }));
    let event_loop = service.register()?;
    loop {
        event_loop.poll(Duration::from_secs(0x7fffffff))?;
    }
}
