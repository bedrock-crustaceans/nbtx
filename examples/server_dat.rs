use facet::Facet;
use nbt::{Encoding, Value};

const SERVERS_DAT: &[u8] = include_bytes!("servers.dat");

#[derive(Facet, Debug)]
struct ServerList {
    servers: Vec<Server>,
}

#[derive(Facet, Debug)]
#[facet(rename_all = "camelCase")]
struct Server {
    name: String,
    ip: String,
    icon: Option<String>,
    hidden: bool,
    accept_textures: Option<bool>,
}

fn main() -> nbt::Result<()> {
    let list: ServerList = nbt::facet::from_slice(SERVERS_DAT, Encoding::BigEndian)?;
    for server in &list.servers {
        let icon = server.icon.as_ref().map_or(0, String::len);
        println!(
            "{} ({}) hidden={} icon={icon} bytes textures={:?}",
            server.name, server.ip, server.hidden, server.accept_textures
        );
    }

    let value: Value = nbt::from_slice(SERVERS_DAT, Encoding::BigEndian)?;
    let reencoded = nbt::to_vec(&value, Encoding::BigEndian)?;
    assert_eq!(reencoded, SERVERS_DAT);
    println!(
        "re-encoded {} bytes, identical to the original",
        reencoded.len()
    );
    Ok(())
}
