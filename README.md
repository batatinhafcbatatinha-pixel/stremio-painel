# Stremio Control Center

Painel desktop nativo para Windows construído em Rust com egui. O executável incorpora o worker PowerShell; Python não é necessário para abrir o painel.

## Compilar e abrir

```powershell
cargo build --release
.\target\release\stremio-painel.exe
```

Na aba Configurações, escolha a pasta que contém os 11 checkouts. Por padrão o painel usa A:\Projetos ou a variável STREMIO_ROOT.

- Visão geral: monitoramento de cinco serviços com início/parada e status de porta.
- Instalar na TV: LG webOS (IPv4 e código Developer Mode) ou Samsung Tizen (IPv4 e perfil de assinatura).
- Gerar pacotes: APK Android e ZIP portátil Windows.
- Conta Stremio: login na conta e instalação dos addons locais, com o estado de cada servidor e addon.
- Dependências: tamanho em disco, download e remoção das dependências de cada servidor (npm, build Rust, .venv do Subgen), do app da TV, da CLI LG webOS e da CLI Samsung Tizen (Tizen Studio 6.1 web-cli, instalada em C:\tizen-studio ou em TIZEN_STUDIO).
- Atividade: logs das operações, com busca e erros destacados.
- Torrentio: sem banco configurado, usa o catálogo público como fonte e aplica os filtros e a ordenação do nosso fork no PC. Para catálogo próprio, informe DATABASE_URI em Configurações.

O painel usa Windows Job Objects para encerrar as árvores de processos iniciadas por ele. PowerShell 7 e as ferramentas exigidas pelos checkouts são necessários para executar as tarefas. Os serviços Python continuam precisando do próprio ambiente Python.

Os builds completos e a instalação na TV dependem de SDKs e de um dispositivo disponível.

## Projetos ausentes

Use **Clonar** na lista de servidores ou em **Configurações → Projetos detectados**. Quando o Git não está instalado, o botão muda para **Baixar** e o painel baixa e extrai o ZIP da branch padrão do repositório. Com Git instalado, continua clonando com submódulos. O painel baixa os repositórios de `batatinhafcbatatinha-pixel`, incluindo seus forks. `stremio-core` usa `Stremio/stremio-core`; para `stremio-tv-tools`, **Preparar** cria o pacote local e instala as ferramentas npm. Node.js/npm é necessário para preparar ferramentas.

O download ZIP não inclui histórico Git nem o conteúdo de submódulos; projetos que dependem deles podem precisar de preparação adicional. A detecção do botão acontece ao abrir o painel.

Acompanhe a operação em **Atividade**. Pastas existentes nunca são substituídas. O projeto fica disponível somente após a conclusão; uma operação interrompida pode deixar uma pasta temporária `.clone-*` no workspace.


Para instalar o Torrentio Fork em outra máquina/TV da mesma rede, abra
http://IP-DO-PC:7000/sort=qualitysmallest/configure e instale na conta Stremio usada
na TV. O servidor precisa continuar aberto no PC. O catálogo público é uma
dependência desse modo; os ajustes do fork são executados localmente.
