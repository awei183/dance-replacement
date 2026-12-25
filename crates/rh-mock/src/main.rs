use clap::Parser;
use tokio::net::TcpListener;

/// 在本机模拟 RunningHub 接口，供开发和集成测试使用。
#[derive(Parser)]
struct Args {
    /// 本地监听端口，0 表示自动分配。
    #[arg(long, default_value_t = 8788)]
    port: u16,
    /// 让所有任务在首次轮询后失败。
    #[arg(long)]
    fail: bool,
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let args = Args::parse();
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, args.port)).await?;
    println!("RunningHub mock 已启动，另开终端执行：");
    println!(
        "export RH_CLI_TEST_API_ORIGIN=http://{}",
        listener.local_addr()?
    );
    println!(
        "export RUNNINGHUB_API_KEY=local-test-key RH_CLI_TEST_POLL_DELAY_MS=0 RH_DATABASE_PATH=.rh/mock.sqlite3"
    );
    rh_mock::serve(listener, args.fail).await
}
