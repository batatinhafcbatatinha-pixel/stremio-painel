[English](README.md) | **Português (Brasil)**

# Stremio Control Center

Painel de Windows, em Rust com egui, para rodar os serviços do fork e instalar nas TVs a partir de um lugar só. O worker em PowerShell vai dentro do executável, então não precisa de Python para abrir.

## Compilar e abrir

```powershell
cargo build --release
.\target\release\stremio-painel.exe
```

Em Configurações, escolha a pasta onde ficam os repositórios do fork (ou use `STREMIO_ROOT`).

## O que faz

- **Visão geral:** inicia, para e acompanha os serviços locais, com o status de cada porta.
- **Instalar na TV:** LG webOS (IP e senha do Developer Mode) ou Samsung Tizen (IP e perfil de assinatura). Nas LG de 2018 e 2019 (webOS 4), gera e instala sozinho o pacote mais leve delas.
- **Gerar pacotes:** o APK de Android e o zip portátil do app nativo de Windows.
- **Conta Stremio:** entra na conta e instala os addons locais (Torrentio, Subgen, TV ao vivo e outros), com o estado de cada servidor e addon. Se o IP do PC mudar, a sincronização troca o endereço antigo do mesmo addon em vez de deixar uma cópia sem resposta na conta.
- **Dependências:** tamanho em disco, download e remoção das dependências de cada serviço (npm, builds Rust, `.venv` do Subgen), do app da TV, da CLI webOS da LG e da CLI Tizen da Samsung.
- **Atividade:** logs de cada operação, com busca e erros destacados.

Os processos iniciados pelo painel ficam presos a Job Objects do Windows, então fechar o painel encerra a árvore inteira. Precisa do PowerShell 7 e das ferramentas que cada projeto usa. Os serviços em Python continuam precisando do próprio ambiente Python, e a instalação na TV precisa dos SDKs e de uma TV na rede.

## Projetos ausentes

Use Clonar na lista de servidores ou em Configurações › Projetos detectados. Sem Git instalado, o botão vira Baixar e o painel baixa e extrai o zip da branch padrão (sem histórico nem submódulos, então alguns projetos podem precisar de preparação extra). Pastas existentes nunca são substituídas. Acompanhe em Atividade.

## Torrentio em outros aparelhos

Para usar o Torrentio do fork em outro aparelho da mesma rede, abra `http://IP_DO_PC:7000/sort=qualitysmallest/configure` e instale na conta Stremio que o aparelho usa. O painel precisa continuar aberto no PC. Sem banco próprio (`DATABASE_URI` em Configurações), ele usa o catálogo público como fonte e aplica os filtros e a ordenação do fork localmente.

O mesmo servidor na porta 7000 serve dois addons: **Torrentio Fork** e **Torrentio Fork RD**. Para ter o RD, salve a chave do Real-Debrid (real-debrid.com/apitoken) em Configurações › Torrentio; ela fica no Gerenciador de Credenciais do Windows. Cada um tem seus botões Instalar e Remover em Conta Stremio.

## Tocar torrents na TV

Torrent precisa de um servidor de streaming, que baixa os pedaços e entrega o vídeo ao player. O app da TV deixa escolher, em Configurações › Onde baixar os torrents:

- **Servidor da TV:** vem dentro do app, na LG e na Samsung, e roda na própria TV. Não precisa do PC, mas é mais lento e não converte formatos que a TV não toca. TVs recentes fazem sozinhas a faixa de cenas, o X-Ray e o ajuste das legendas; as antigas ficam sem.
- **Servidor do PC:** o **Streaming** do painel (porta 11470). Converte formatos, faz a faixa de cenas também para TVs antigas, menos as LG de 2018 e 2019 (o X-Ray precisa do Subgen) e é mais rápido; o PC precisa ficar ligado.

Para o servidor do PC, baixe **Servidor de streaming** em Dependências: é o `server.js` oficial do Stremio (4.24.0, de dl.strem.io) com o FFmpeg 9.1, os dois conferidos por SHA-256. Ele roda com o Node do PC; não precisa do Stremio desktop. Se o stremio-mobile estiver clonado, o painel aplica os ajustes do servidor do celular: os limites de velocidade cedem quando o player está sem vídeo e o bloco que o player espera, quando atrasa, é pedido de novo a outro peer. O mesmo FFmpeg serve ao Subgen.

O endereço do PC já vem preenchido no app da TV quando o painel o instala. Se o Stremio desktop estiver aberto, ele já ocupa a porta 11470 e serve a TV do mesmo jeito.
