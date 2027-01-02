{ inputs, ... }:
{
  perSystem =
    {
      config,
      pkgs,
      rustPlatformFor,
      ...
    }:
    let
      rustPlatform = rustPlatformFor pkgs;
    in
    {
      packages.leap-qr-site = rustPlatform.buildRustPackage {
        pname = "leap-qr-site";
        version = "0.2.0";
        src = inputs.self;

        cargoLock = {
          lockFile = ./../Cargo.lock;
          outputHashes = {
            "quircs-0.10.3" = "sha256-EfqYIk94LBmQOyROOOtbT6N13CkNv/dqlUK5/svRyX4=";
          };
        };

        nativeBuildInputs = with pkgs; [
          trunk
          config.packages.wasm-bindgen-cli_0_2_130
          dart-sass
          lld
        ];

        buildPhase = ''
          runHook preBuild
          pushd leap-qr-site
          trunk build --release --offline
          popd
          runHook postBuild
        '';

        checkPhase = ''
          runHook preCheck
          cargo test --package leap-qr-site --offline
          runHook postCheck
        '';

        installPhase = ''
          runHook preInstall
          mkdir -p $out
          cp -r leap-qr-site/dist $out/
          runHook postInstall
        '';
      };
    };
}
