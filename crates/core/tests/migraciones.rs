//! Una migración ya publicada no se puede cambiar, ni siquiera un comentario: cada base guarda la
//! huella (SHA-384) de las que aplicó y, si un archivo cambia, se niega a abrirse («migration N was
//! previously applied but has been modified»). Para cambiar el esquema, añade una migración nueva y
//! su huella aquí abajo.

use sha2::{Digest, Sha384};

const PUBLICADAS: &[(&str, &str)] = &[
    ("0001_init.sql", "c52bcc5ab39d2eb1af98d9009e102bea11e987a3b261a16d8cf9907ff51ff84e2f01cdddce5e247bde00fff55b0bd23a"),
    ("0002_users.sql", "53d6727a65e4a222033c5a4a52a66d0d97880a27a1fa69aea8daa0adbe43729e36ee55b95dc9fbc9733df367b37953d4"),
    ("0003_clickup_core.sql", "40203db9ed896a63fce2b948b995152c563d3115f9333b06895f8a7daf9f0aca9d64d692c0c8cff7309d4e106e335e28"),
    ("0004_advanced.sql", "24524e9635891f73659d97f6688ab4bb22aa5286d60a77bed448ea201a5342d5d2bc2cf17c2064a21831a34150ccff26"),
    ("0005_token_scopes.sql", "64fc44c5d86046ee264eb9492510d749b76da11dbdd32446e45a7f74f5daa77512dd64d50910a8aa0b525b1fea8846c1"),
    ("0006_push.sql", "04908872b4938491aa379ac9311e0f5738a1970f0563fac73767f486c326bb802f0e629c4e160779c68f5a75055a893d"),
    ("0007_sync.sql", "66723a15c5629c95580e44869238cc9444825ef6c3923a34b8e243a74763d55419bd3bef45b011f23646938886c3073d"),
    ("0008_collab.sql", "fd5ac47bca75e70c49ff2e9322a13c25e96ab69be9522b2e08af023e50e087ec677de65eee9920c72b40429822d6d6f7"),
    ("0009_people.sql", "61412b2e3a69892084439d5d1c35c90c3d49acaa49f05992076341327759a39274b584219284a3100917a91b82c93093"),
    ("0010_offline.sql", "f1e147b1b605beb6fbe4a9e6919f4fa89e568628fe5910ed9ccc747d3322108991faa2ad781e3cb39d337d90b0884091"),
    ("0011_field_scope.sql", "0339d99b2d886e6a12528962793199f00593066cef90b40dda7552b0baba73dc12be3626cbeddfad551063e0a9612df3"),
    ("0012_time_rules.sql", "6c05e4820e9df102e67ea44e9bbb98d232154f334141b25d51e3dcded3981c644d38125d29302f6f7b993a63a90ba3eb"),
    ("0013_doc_tree.sql", "bef87f2ab76d3e799e67e51348d4022c6ec0b8da2431402647a077820f3431fa1ba165b52ef1565d0adf5a05472741fc"),
    ("0014_team.sql", "8f13c84d6c40a324896207912c31f661c2e0c6236107718e8a2ec130cd8fb51bdbe27e7c61e4df8b0c415e83277db919"),
    ("0015_workspaces.sql", "3c3bd19bfa6c8f05a918ea34350f75f5dc5f172b5e62d2f84a60e36ed4525f6e24d6f11042a95ffe8f841adf59e51d50"),
    ("0016_workspace_team.sql", "0fe1bea35088566a4fb4aa0cb73c00c043e67c9edcd8ce67a27cf49c6f35ede9080ee2aade82f34121d3ecd5ebdb09fe"),
    ("0017_permissions.sql", "e383dbc2e8f308c1f67c6c2d6911df93245c00e5a9129553d53e4b11fd020928bb82f16e5a370cff6a67e7cf6d03fe23"),
    ("0018_groups.sql", "b95bc3cd35fbad1c92621110158f31f4bca653faa009693d9190e9016eff94d8a105bbd03f8b129db1de8005df04d292"),
    ("0019_comment_edit.sql", "64017971df545c25805625b89ee746cd4941414695a7f55feba8bde7ee4afed10170f4fafee478676ab0ce38c181ff97"),
];

#[test]
fn las_migraciones_publicadas_no_cambian() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut archivos: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".sql"))
        .collect();
    archivos.sort();
    for (nombre, huella) in PUBLICADAS {
        let contenido = std::fs::read(dir.join(nombre)).unwrap_or_else(|_| panic!("falta la migración {nombre}"));
        assert_eq!(
            hex::encode(Sha384::digest(&contenido)),
            *huella,
            "{nombre} cambió: las bases que ya la aplicaron no podrán abrirse. Deja el archivo como estaba y pon el cambio en una migración nueva."
        );
    }
    for nombre in &archivos {
        assert!(
            PUBLICADAS.iter().any(|(n, _)| n == nombre),
            "migración nueva sin huella: añade {nombre} a PUBLICADAS en tests/migraciones.rs"
        );
    }
}
