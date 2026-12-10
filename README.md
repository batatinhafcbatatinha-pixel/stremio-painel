# Painel Stremio

Aplicativo desktop para Windows, em Python 3.12+ com Tkinter, que gerencia os checkouts locais do fork.

## Como usar

Execute `pythonw Painel.pyw` ou abra o arquivo Painel.pyw. Escolha a pasta que contém os projetos (por exemplo, A:\Projetos).

- **Servidores:** inicie e pare individualmente Dublantio, Torrentio, Subgen, Live TV e TV 2008-2016. Torrentio requer uma DATABASE_URI PostgreSQL.
- **Instalar na TV:** escolha LG webOS ou Samsung Tizen, informe o IP e, para LG, o código do Developer Mode. Para Samsung, configure o SDK, certificados e perfil de assinatura.
- **Gerar pacotes:** compila APKs Android e ZIP portátil Windows pelos scripts dos projetos locais.
- O painel mostra logs e encerra as árvores de processos que iniciou ao fechar.

## Requisitos

Python com Tkinter, Node.js/npm, Rust/Cargo, PowerShell 7, Android SDK/JDK e SDK da TV, conforme a operação. Os projetos precisam estar disponíveis localmente com os nomes esperados. O painel não fornece credenciais nem conteúdo audiovisual.

## Testes

`python -m unittest discover -v`

Os builds completos e a instalação física na TV dependem dos SDKs, credenciais e dispositivo.
