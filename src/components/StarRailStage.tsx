import { useEffect, useRef } from 'react';
import * as THREE from 'three';
import type { LaunchPhase } from '../types';

interface StarRailStageProps {
  phase: LaunchPhase;
}

function readIsDark(): boolean {
  if (typeof document === 'undefined') return true;
  return (
    document.documentElement.dataset.theme === 'dark' ||
    document.documentElement.classList.contains('dark')
  );
}

export function StarRailStage({ phase }: StarRailStageProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const phaseRef = useRef<LaunchPhase>(phase);
  phaseRef.current = phase;

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const reducedMotion =
      typeof window !== 'undefined' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (reducedMotion || typeof WebGLRenderingContext === 'undefined') return;

    let renderer: THREE.WebGLRenderer | null = null;
    try {
      renderer = new THREE.WebGLRenderer({
        antialias: true,
        alpha: true,
        powerPreference: 'high-performance',
      });
    } catch {
      return;
    }

    const width = Math.max(container.clientWidth, 480);
    const height = Math.max(container.clientHeight, 300);
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(width, height, false);
    renderer.domElement.className = 'sr-three-canvas';
    container.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(38, width / height, 0.1, 120);
    camera.position.set(0, 0.25, 7.6);

    const worldGroup = new THREE.Group();
    scene.add(worldGroup);

    const planetGroup = new THREE.Group();
    planetGroup.position.set(2.35, 0.18, 0);
    planetGroup.rotation.z = -0.34;
    worldGroup.add(planetGroup);

    // Y2K Iridescent Planet Shader aligned with bassaps-design-system palette
    const planetMat = new THREE.ShaderMaterial({
      uniforms: {
        uPink: { value: new THREE.Color('#FF78BC') },
        uLavender: { value: new THREE.Color('#AE94E8') },
        uBlue: { value: new THREE.Color('#59B5F5') },
        uTime: { value: 0 },
        uDark: { value: readIsDark() ? 1.0 : 0.0 },
        uEnergy: { value: 0.0 },
      },
      vertexShader: `
        varying vec3 vNormal;
        varying vec3 vViewPos;
        varying vec3 vLocal;
        void main() {
          vLocal = position;
          vec4 mv = modelViewMatrix * vec4(position, 1.0);
          vNormal = normalize(normalMatrix * normal);
          vViewPos = -mv.xyz;
          gl_Position = projectionMatrix * mv;
        }
      `,
      fragmentShader: `
        uniform vec3 uPink;
        uniform vec3 uLavender;
        uniform vec3 uBlue;
        uniform float uTime;
        uniform float uDark;
        uniform float uEnergy;
        varying vec3 vNormal;
        varying vec3 vViewPos;
        varying vec3 vLocal;
        void main() {
          vec3 N = normalize(vNormal);
          vec3 V = normalize(vViewPos);
          vec3 L = normalize(vec3(-0.65, 0.85, 0.95));
          float diag = clamp(0.5 + 0.42 * (vLocal.x * 0.58 - vLocal.y * 0.52) + 0.08 * sin(uTime * 0.9), 0.0, 1.0);
          vec3 mid = mix(uPink, uLavender, smoothstep(0.0, 0.52, diag));
          vec3 baseCol = mix(mid, uBlue, smoothstep(0.45, 1.0, diag));
          float diff = max(dot(N, L), 0.0) * 0.58 + 0.42;
          vec3 H = normalize(L + V);
          float spec = pow(max(dot(N, H), 0.0), 42.0) * 0.56;
          float fresnel = pow(1.0 - max(dot(N, V), 0.0), 2.2);
          vec3 rim = mix(vec3(1.0), uBlue, 0.32) * fresnel * (0.58 + uEnergy * 0.35);
          vec3 col = baseCol * (0.82 + 0.24 * diff) + vec3(spec) + rim;
          gl_FragColor = vec4(col, 0.96);
        }
      `,
      transparent: true,
    });

    const planetGeo = new THREE.SphereGeometry(1.42, 48, 36);
    const planetMesh = new THREE.Mesh(planetGeo, planetMat);
    planetGroup.add(planetMesh);

    // Latitude / longitude cyber wireframe overlay on the planet
    const gridGeo = new THREE.SphereGeometry(1.445, 16, 12);
    const gridWire = new THREE.WireframeGeometry(gridGeo);
    const gridMat = new THREE.LineBasicMaterial({
      color: 0xffffff,
      transparent: true,
      opacity: 0.24,
    });
    const gridLines = new THREE.LineSegments(gridWire, gridMat);
    planetGroup.add(gridLines);

    // Primary metallic chrome orbital ring
    const ringOuterGeo = new THREE.TorusGeometry(2.38, 0.055, 20, 120);
    const ringOuterMat = new THREE.MeshStandardMaterial({
      color: 0xd6dce8,
      emissive: 0x3b2c68,
      emissiveIntensity: 0.42,
      metalness: 0.92,
      roughness: 0.14,
    });
    const ringOuter = new THREE.Mesh(ringOuterGeo, ringOuterMat);
    ringOuter.rotation.x = Math.PI * 0.47;
    planetGroup.add(ringOuter);

    // Secondary fine neon blue telemetry ring
    const ringInnerGeo = new THREE.TorusGeometry(2.75, 0.018, 12, 128);
    const ringInnerMat = new THREE.MeshBasicMaterial({
      color: 0x59b5f5,
      transparent: true,
      opacity: 0.72,
    });
    const ringInner = new THREE.Mesh(ringInnerGeo, ringInnerMat);
    ringInner.rotation.set(Math.PI * 0.44, 0.22, -0.18);
    planetGroup.add(ringInner);

    // Orbiting Y2K diamond star crystals
    const crystalGeo = new THREE.OctahedronGeometry(0.16, 0);
    const crystalMat1 = new THREE.MeshStandardMaterial({
      color: 0xff78bc,
      emissive: 0xff78bc,
      emissiveIntensity: 0.55,
      metalness: 0.5,
      roughness: 0.2,
    });
    const crystalMat2 = new THREE.MeshStandardMaterial({
      color: 0x59b5f5,
      emissive: 0x59b5f5,
      emissiveIntensity: 0.55,
      metalness: 0.5,
      roughness: 0.2,
    });
    const crystal1 = new THREE.Mesh(crystalGeo, crystalMat1);
    const crystal2 = new THREE.Mesh(crystalGeo, crystalMat2);
    crystal2.scale.setScalar(0.72);
    const orbitSatellites = new THREE.Group();
    crystal1.position.set(2.38, 0.25, 0.1);
    crystal2.position.set(-2.55, -0.35, 0.4);
    orbitSatellites.add(crystal1, crystal2);
    planetGroup.add(orbitSatellites);

    // Ambient distant starfield particles
    const starCount = 190;
    const starPositions = new Float32Array(starCount * 3);
    for (let i = 0; i < starCount; i++) {
      starPositions[i * 3] = (Math.random() - 0.5) * 18;
      starPositions[i * 3 + 1] = (Math.random() - 0.5) * 8;
      starPositions[i * 3 + 2] = (Math.random() - 0.5) * 7 - 2.0;
    }
    const starGeo = new THREE.BufferGeometry();
    starGeo.setAttribute('position', new THREE.BufferAttribute(starPositions, 3));
    const starMat = new THREE.PointsMaterial({
      color: 0xf6f1ff,
      size: 0.055,
      transparent: true,
      opacity: 0.72,
    });
    const stars = new THREE.Points(starGeo, starMat);
    scene.add(stars);

    const ambient = new THREE.AmbientLight(0xd6dce8, 1.15);
    const keyLight = new THREE.DirectionalLight(0xff78bc, 2.4);
    keyLight.position.set(-4, 4, 6);
    const rimLight = new THREE.DirectionalLight(0x59b5f5, 2.2);
    rimLight.position.set(5, -3, 4);
    scene.add(ambient, keyLight, rimLight);

    let targetRotX = 0;
    let targetRotY = 0;
    let dragOffsetY = 0;
    let dragging = false;
    let lastClientX = 0;

    const onPointerMove = (e: PointerEvent) => {
      const rect = container.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;
      if (dragging) {
        dragOffsetY += (e.clientX - lastClientX) * 0.008;
        lastClientX = e.clientX;
        return;
      }
      const nx = ((e.clientX - rect.left) / rect.width) * 2 - 1;
      const ny = ((e.clientY - rect.top) / rect.height) * 2 - 1;
      targetRotY = nx * 0.22;
      targetRotX = ny * 0.14;
    };
    const onPointerDown = (e: PointerEvent) => {
      dragging = true;
      lastClientX = e.clientX;
    };
    const onPointerUp = () => {
      dragging = false;
    };
    const onPointerLeave = () => {
      dragging = false;
      targetRotX = 0;
      targetRotY = 0;
    };

    container.addEventListener('pointermove', onPointerMove);
    container.addEventListener('pointerdown', onPointerDown);
    window.addEventListener('pointerup', onPointerUp);
    container.addEventListener('pointerleave', onPointerLeave);

    const onThemeChange = () => {
      const dark = readIsDark();
      planetMat.uniforms.uDark.value = dark ? 1.0 : 0.0;
      starMat.color.set(dark ? 0xf6f1ff : 0x7f6899);
      starMat.opacity = dark ? 0.72 : 0.45;
    };
    onThemeChange();
    document.addEventListener('bassaps-theme-change', onThemeChange);

    const resizeObserver =
      typeof ResizeObserver !== 'undefined'
        ? new ResizeObserver(() => {
            if (!renderer || !container) return;
            const w = Math.max(container.clientWidth, 1);
            const h = Math.max(container.clientHeight, 1);
            camera.aspect = w / h;
            camera.updateProjectionMatrix();
            renderer.setSize(w, h, false);
            planetGroup.position.x = w < 720 ? 0.9 : 2.35;
          })
        : null;
    resizeObserver?.observe(container);

    let rafId = 0;
    let active = true;
    const clock = new THREE.Clock();

    const animate = () => {
      if (!active || !renderer) return;
      rafId = requestAnimationFrame(animate);
      if (document.hidden) return;

      const dt = Math.min(clock.getDelta(), 0.05);
      const elapsed = clock.elapsedTime;
      const curPhase = phaseRef.current;

      const speed =
        curPhase === 'game_running'
          ? 2.2
          : curPhase === 'proxy_only' || curPhase === 'preparing'
            ? 1.45
            : 0.65;
      const targetEnergy = curPhase === 'game_running' ? 1.0 : curPhase === 'proxy_only' ? 0.55 : 0.0;

      planetMat.uniforms.uTime.value = elapsed;
      planetMat.uniforms.uEnergy.value += (targetEnergy - planetMat.uniforms.uEnergy.value) * 0.05;

      planetMesh.rotation.y += dt * 0.24 * speed;
      gridLines.rotation.y = planetMesh.rotation.y;
      orbitSatellites.rotation.y += dt * 0.55 * speed;
      crystal1.rotation.x += dt * 1.4;
      crystal2.rotation.y -= dt * 1.2;
      ringOuter.rotation.z += dt * 0.16 * speed;
      ringInner.rotation.z -= dt * 0.26 * speed;
      stars.rotation.y += dt * 0.03 * speed;

      worldGroup.rotation.y += (targetRotY + dragOffsetY - worldGroup.rotation.y) * 0.07;
      worldGroup.rotation.x += (targetRotX - worldGroup.rotation.x) * 0.07;

      renderer.render(scene, camera);
    };

    animate();

    return () => {
      active = false;
      cancelAnimationFrame(rafId);
      resizeObserver?.disconnect();
      container.removeEventListener('pointermove', onPointerMove);
      container.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('pointerup', onPointerUp);
      container.removeEventListener('pointerleave', onPointerLeave);
      document.removeEventListener('bassaps-theme-change', onThemeChange);
      planetGeo.dispose();
      planetMat.dispose();
      gridGeo.dispose();
      gridWire.dispose();
      gridMat.dispose();
      ringOuterGeo.dispose();
      ringOuterMat.dispose();
      ringInnerGeo.dispose();
      ringInnerMat.dispose();
      crystalGeo.dispose();
      crystalMat1.dispose();
      crystalMat2.dispose();
      starGeo.dispose();
      starMat.dispose();
      renderer?.dispose();
      if (renderer?.domElement.parentNode === container) {
        container.removeChild(renderer.domElement);
      }
    };
  }, []);

  return <div ref={containerRef} className="sr-three-stage" aria-hidden="true" />;
}
