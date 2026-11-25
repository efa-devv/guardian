#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let raiz = guardian_comun::raiz();
    guardian_comun::cargar_env(&raiz);
    guardian_server::ejecutar(&raiz).await
}
