export type LanguageCode =
  | "de"
  | "en"
  | "es"
  | "fr"
  | "it"
  | "pt"
  | "ko"
  | "ja"
  | "zh-CN"
  | "zh-TW";

export const LANGUAGES: { code: LanguageCode; label: string }[] = [
  { code: "de", label: "Deutsch" },
  { code: "en", label: "English" },
  { code: "es", label: "Español" },
  { code: "fr", label: "Français" },
  { code: "it", label: "Italiano" },
  { code: "pt", label: "Português" },
  { code: "ko", label: "한국어" },
  { code: "ja", label: "日本語" },
  { code: "zh-CN", label: "简体中文" },
  { code: "zh-TW", label: "繁體中文" },
];

type Row = [string, ...string[]];
const rows: Row[] = [
  ["设置", "Einstellungen", "Settings", "Ajustes", "Paramètres", "Impostazioni", "Definições", "설정", "設定", "设置", "設定"],
  ["模型来源", "Modellquelle", "Model source", "Fuente del modelo", "Source du modèle", "Fonte del modello", "Fonte do modelo", "모델 소스", "モデルソース", "模型来源", "模型來源"],
  ["快捷键", "Tastenkürzel", "Shortcut", "Atajo", "Raccourci", "Scorciatoia", "Atalho", "단축키", "ショートカット", "快捷键", "快速鍵"],
  ["取景与隐私", "Aufnahme und Datenschutz", "Capture & privacy", "Captura y privacidad", "Capture et confidentialité", "Acquisizione e privacy", "Captura e privacidade", "캡처 및 개인정보 보호", "キャプチャとプライバシー", "取景与隐私", "取景與隱私"],
  ["通用", "Allgemein", "General", "General", "Général", "Generale", "Geral", "일반", "一般", "通用", "一般"],
  ["账户", "Konto", "Account", "Cuenta", "Compte", "Account", "Conta", "계정", "アカウント", "账户", "帳戶"],
  ["界面语言", "Oberflächensprache", "Interface language", "Idioma de la interfaz", "Langue de l’interface", "Lingua dell’interfaccia", "Idioma da interface", "인터페이스 언어", "インターフェース言語", "界面语言", "介面語言"],
  ["语言", "Sprache", "Language", "Idioma", "Langue", "Lingua", "Idioma", "언어", "言語", "语言", "語言"],
  ["保存后，新打开的提问窗口将使用所选服务。", "Neue Fragen verwenden nach dem Speichern den gewählten Dienst.", "New question windows use the selected service after saving.", "Las nuevas preguntas usarán el servicio seleccionado al guardar.", "Les nouvelles questions utiliseront le service choisi après l’enregistrement.", "Le nuove domande useranno il servizio scelto dopo il salvataggio.", "저장 후 새 질문 창에서 선택한 서비스를 사용합니다.", "保存後、新しい質問ウィンドウでは選択したサービスを使います。", "保存后，新打开的提问窗口将使用所选服务。", "儲存後，新開啟的提問視窗會使用所選服務。"],
  ["Codex CLI", "Codex CLI", "Codex CLI", "Codex CLI", "Codex CLI", "Codex CLI", "Codex CLI", "Codex CLI", "Codex CLI", "Codex CLI", "Codex CLI"],
  ["使用本机登录", "Lokale Anmeldung verwenden", "Use local sign-in", "Usar el inicio de sesión local", "Utiliser la connexion locale", "Usa l’accesso locale", "Login local", "로컬 로그인 사용", "ローカルログインを使用", "使用本机登录", "使用本機登入"],
  ["兼容接口", "Kompatible API", "Compatible API", "API compatible", "API compatible", "API compatibile", "API compatível", "호환 API", "互換 API", "兼容接口", "相容介面"],
  ["云端或本地模型", "Cloud- oder lokales Modell", "Cloud or local model", "Modelo en la nube o local", "Modèle cloud ou local", "Modello cloud o locale", "Modelo na nuvem ou local", "클라우드 또는 로컬 모델", "クラウドまたはローカルモデル", "云端或本地模型", "雲端或本機模型"],
  ["Quick Ask 中转站", "Quick Ask Relay", "Quick Ask Relay", "Relay de Quick Ask", "Relais Quick Ask", "Relay Quick Ask", "Relay do Quick Ask", "Quick Ask 릴레이", "Quick Ask リレー", "Quick Ask 中转站", "Quick Ask 中轉站"],
  ["登录后自动配置", "Nach der Anmeldung automatisch konfigurieren", "Configure automatically after sign-in", "Configurar automáticamente al iniciar sesión", "Configurer automatiquement après connexion", "Configura automaticamente dopo l’accesso", "Configurar automaticamente após o login", "로그인 후 자동 구성", "ログイン後に自動設定", "登录后自动配置", "登入後自動設定"],
  ["模型名称（可选）", "Modellname (optional)", "Model name (optional)", "Nombre del modelo (opcional)", "Nom du modèle (facultatif)", "Nome modello (facoltativo)", "Nome do modelo (opcional)", "모델 이름(선택 사항)", "モデル名（任意）", "模型名称（可选）", "模型名稱（選填）"],
  ["跟随 Codex 默认模型", "Codex-Standardmodell verwenden", "Use the Codex default model", "Usar el modelo predeterminado de Codex", "Utiliser le modèle Codex par défaut", "Usa il modello predefinito di Codex", "Usar o modelo padrão do Codex", "Codex 기본 모델 사용", "Codex の既定モデルを使用", "跟随 Codex 默认模型", "跟隨 Codex 預設模型"],
  ["使用独立的临时会话", "Separate temporäre Sitzung verwenden", "Use a separate temporary session", "Usar una sesión temporal independiente", "Utiliser une session temporaire séparée", "Usa una sessione temporanea separata", "Usar uma sessão temporária separada", "별도의 임시 세션 사용", "独立した一時セッションを使用", "使用独立的临时会话", "使用獨立的暫存工作階段"],
  ["模型", "Modell", "Model", "Modelo", "Modèle", "Modello", "Modelo", "모델", "モデル", "模型", "模型"],
  ["刷新模型列表", "Modellliste aktualisieren", "Refresh model list", "Actualizar la lista de modelos", "Actualiser la liste des modèles", "Aggiorna elenco modelli", "Atualizar lista de modelos", "모델 목록 새로 고침", "モデル一覧を更新", "刷新模型列表", "重新整理模型清單"],
  ["暂无可用的对话模型", "Keine Chatmodelle verfügbar", "No chat models available", "No hay modelos de chat disponibles", "Aucun modèle de conversation disponible", "Nessun modello conversazionale disponibile", "Nenhum modelo de conversa disponível", "사용 가능한 대화 모델이 없습니다", "利用可能なチャットモデルがありません", "暂无可用的对话模型", "目前沒有可用的對話模型"],
  ["快捷键只对下一次选取生效", "Das Tastenkürzel gilt nur für die nächste Auswahl", "The shortcut applies only to the next selection", "El atajo solo se aplica a la próxima selección", "Le raccourci ne s’applique qu’à la prochaine sélection", "La scorciatoia vale solo per la prossima selezione", "단축키는 다음 선택에만 적용됩니다", "ショートカットは次の選択にのみ有効です", "快捷键只对下一次选取生效", "快速鍵只對下一次選取生效"],
  ["快速提问", "Schnell fragen", "Quick Ask", "Pregunta rápida", "Question rapide", "Domanda rapida", "Pergunta rápida", "빠른 질문", "クイック質問", "快速提问", "快速提問"],
  ["恢复默认快捷键", "Standard-Tastenkürzel wiederherstellen", "Restore default shortcut", "Restaurar el atajo predeterminado", "Rétablir le raccourci par défaut", "Ripristina scorciatoia predefinita", "Restaurar atalho padrão", "기본 단축키 복원", "既定のショートカットに戻す", "恢复默认快捷键", "還原預設快速鍵"],
  ["获取附近上下文", "Kontext in der Nähe erfassen", "Read nearby context", "Obtener contexto cercano", "Lire le contexte voisin", "Leggi il contesto vicino", "Obter contexto próximo", "주변 컨텍스트 가져오기", "周辺コンテキストを取得", "获取附近上下文", "取得附近內容"],
  ["登录桌面后自动启动", "Beim Anmelden automatisch starten", "Start automatically when you sign in", "Iniciar automáticamente al iniciar sesión", "Démarrer automatiquement à la connexion", "Avvia automaticamente all’accesso", "Iniciar automaticamente ao entrar", "로그인 시 자동 시작", "ログイン時に自動起動", "登录桌面后自动启动", "登入桌面後自動啟動"],
  ["保存设置", "Einstellungen speichern", "Save settings", "Guardar ajustes", "Enregistrer les paramètres", "Salva impostazioni", "Guardar definições", "설정 저장", "設定を保存", "保存设置", "儲存設定"],
  ["已保存", "Gespeichert", "Saved", "Guardado", "Enregistré", "Salvato", "Guardado", "저장됨", "保存しました", "已保存", "已儲存"],
  ["有未保存的更改", "Ungespeicherte Änderungen", "Unsaved changes", "Cambios sin guardar", "Modifications non enregistrées", "Modifiche non salvate", "Alterações não guardadas", "저장되지 않은 변경 사항", "未保存の変更", "有未保存的更改", "有未儲存的變更"],
  ["登录中转站", "Relay anmelden", "Sign in to Relay", "Iniciar sesión en Relay", "Se connecter au relais", "Accedi al relay", "Entrar no Relay", "릴레이 로그인", "リレーにログイン", "登录中转站", "登入中轉站"],
  ["管理账户", "Konto verwalten", "Manage account", "Administrar cuenta", "Gérer le compte", "Gestisci account", "Gerir conta", "계정 관리", "アカウントを管理", "管理账户", "管理帳戶"],
  ["登录", "Anmelden", "Sign in", "Iniciar sesión", "Se connecter", "Accedi", "Entrar", "로그인", "ログイン", "登录", "登入"],
  ["退出登录", "Abmelden", "Sign out", "Cerrar sesión", "Se déconnecter", "Esci", "Sair", "로그아웃", "ログアウト", "退出登录", "登出"],
  ["注册并登录", "Registrieren und anmelden", "Register and sign in", "Registrarse e iniciar sesión", "S’inscrire et se connecter", "Registrati e accedi", "Registar e entrar", "가입하고 로그인", "登録してログイン", "注册并登录", "註冊並登入"],
  ["使用浏览器登录", "Mit Browser anmelden", "Sign in with browser", "Iniciar sesión con el navegador", "Se connecter avec le navigateur", "Accedi con il browser", "Entrar pelo navegador", "브라우저로 로그인", "ブラウザーでログイン", "使用浏览器登录", "使用瀏覽器登入"],
  ["取消", "Abbrechen", "Cancel", "Cancelar", "Annuler", "Annulla", "Cancelar", "취소", "キャンセル", "取消", "取消"],
  ["关闭", "Schließen", "Close", "Cerrar", "Fermer", "Chiudi", "Fechar", "닫기", "閉じる", "关闭", "關閉"],
  ["打开设置", "Einstellungen öffnen", "Open settings", "Abrir ajustes", "Ouvrir les paramètres", "Apri impostazioni", "Abrir definições", "설정 열기", "設定を開く", "打开设置", "開啟設定"],
  ["选区", "Auswahl", "Selection", "Selección", "Sélection", "Selezione", "Seleção", "선택 영역", "選択範囲", "选区", "選取區域"],
  ["整屏", "Gesamter Bildschirm", "Full screen", "Pantalla completa", "Plein écran", "Schermo intero", "Tela inteira", "전체 화면", "全画面", "整屏", "整個螢幕"],
  ["当前显示器", "Aktueller Monitor", "Current monitor", "Monitor actual", "Moniteur actuel", "Monitor corrente", "Monitor atual", "현재 모니터", "現在のモニター", "当前显示器", "目前顯示器"],
  ["已附上下文", "Kontext angehängt", "Context attached", "Contexto adjunto", "Contexte joint", "Contesto allegato", "Contexto anexado", "컨텍스트 첨부됨", "コンテキストを添付済み", "已附上下文", "已附加內容"],
  ["仅选区", "Nur Auswahl", "Selection only", "Solo selección", "Sélection uniquement", "Solo selezione", "Apenas seleção", "선택 영역만", "選択範囲のみ", "仅选区", "僅選取區域"],
  ["仅截图", "Nur Screenshot", "Screenshot only", "Solo captura", "Capture uniquement", "Solo screenshot", "Apenas captura de ecrã", "스크린샷만", "スクリーンショットのみ", "仅截图", "僅截圖"],
  ["这是什么？", "Was ist das?", "What is this?", "¿Qué es esto?", "Qu’est-ce que c’est ?", "Che cos’è?", "O que é isto?", "이게 무엇인가요?", "これは何ですか？", "这是什么？", "這是什麼？"],
  ["预览选区", "Auswahl anzeigen", "Preview selection", "Previsualizar selección", "Aperçu de la sélection", "Anteprima selezione", "Pré-visualizar seleção", "선택 영역 미리 보기", "選択範囲をプレビュー", "预览选区", "預覽選取區域"],
  ["收起预览", "Vorschau ausblenden", "Hide preview", "Ocultar vista previa", "Masquer l’aperçu", "Nascondi anteprima", "Ocultar pré-visualização", "미리 보기 접기", "プレビューを閉じる", "收起预览", "收合預覽"],
  ["继续追问…", "Weiterfragen…", "Ask a follow-up…", "Hacer otra pregunta…", "Poser une question complémentaire…", "Fai una domanda successiva…", "Fazer outra pergunta…", "계속 질문하기…", "続けて質問…", "继续追问…", "繼續追問…"],
  ["针对选区提问…", "Zur Auswahl fragen…", "Ask about the selection…", "Preguntar sobre la selección…", "Questionner sur la sélection…", "Chiedi sulla selezione…", "Perguntar sobre a seleção…", "선택 영역에 대해 질문…", "選択範囲について質問…", "针对选区提问…", "針對選取區域提問…"],
  ["针对选中文字提问…", "Zum ausgewählten Text fragen…", "Ask about the selected text…", "Preguntar sobre el texto seleccionado…", "Questionner sur le texte sélectionné…", "Chiedi sul testo selezionato…", "Perguntar sobre o texto selecionado…", "선택한 텍스트에 대해 질문…", "選択したテキストについて質問…", "针对选中文字提问…", "針對選取文字提問…"],
  ["附上整屏", "Gesamten Bildschirm anhängen", "Attach full screen", "Adjuntar pantalla completa", "Joindre le plein écran", "Allega schermo intero", "Anexar ecrã inteiro", "전체 화면 첨부", "全画面を添付", "附上整屏", "附加整個螢幕"],
  ["就选中内容打开新浮窗", "Für die Auswahl ein neues Fenster öffnen", "Open a new window for the selection", "Abrir una ventana nueva para la selección", "Ouvrir une nouvelle fenêtre pour la sélection", "Apri una nuova finestra per la selezione", "Abrir uma nova janela para a seleção", "선택한 내용으로 새 창 열기", "選択内容で新しいウィンドウを開く", "就选中内容打开新浮窗", "就選取內容開啟新浮窗"],
  ["正在思考…", "Denke nach…", "Thinking…", "Pensando…", "Réflexion…", "Sto elaborando…", "A pensar…", "생각 중…", "考えています…", "正在思考…", "正在思考…"],
  ["已停止", "Gestoppt", "Stopped", "Detenido", "Arrêté", "Interrotto", "Parado", "중지됨", "停止しました", "已停止", "已停止"],
  ["发送", "Senden", "Send", "Enviar", "Envoyer", "Invia", "Enviar", "보내기", "送信", "发送", "傳送"],
  ["服务地址", "Dienstadresse", "Service URL", "Dirección del servicio", "Adresse du service", "Indirizzo del servizio", "Endereço do serviço", "서비스 주소", "サービス URL", "服务地址", "服務位址"],
  ["正在同步模型…", "Modelle werden synchronisiert…", "Syncing models…", "Sincronizando modelos…", "Synchronisation des modèles…", "Sincronizzazione dei modelli…", "A sincronizar modelos…", "모델 동기화 중…", "モデルを同期中…", "正在同步模型…", "正在同步模型…"],
  ["正在获取模型…", "Modelle werden abgerufen…", "Fetching models…", "Obteniendo modelos…", "Récupération des modèles…", "Recupero dei modelli…", "A obter modelos…", "모델 가져오는 중…", "モデルを取得中…", "正在获取模型…", "正在取得模型…"],
  ["获取可用模型", "Verfügbare Modelle abrufen", "Fetch available models", "Obtener modelos disponibles", "Récupérer les modèles disponibles", "Recupera i modelli disponibili", "Obter modelos disponíveis", "사용 가능한 모델 가져오기", "利用可能なモデルを取得", "获取可用模型", "取得可用模型"],
  ["可用模型", "Verfügbare Modelle", "Available models", "Modelos disponibles", "Modèles disponibles", "Modelli disponibili", "Modelos disponíveis", "사용 가능한 모델", "利用可能なモデル", "可用模型", "可用模型"],
  ["选择模型", "Modell auswählen", "Select model", "Seleccionar modelo", "Sélectionner un modèle", "Seleziona modello", "Selecionar modelo", "모델 선택", "モデルを選択", "选择模型", "選擇模型"],
  ["中转站可用模型", "Verfügbare Relay-Modelle", "Relay models", "Modelos disponibles del Relay", "Modèles disponibles du relais", "Modelli disponibili nel relay", "Modelos disponíveis no Relay", "릴레이 사용 가능 모델", "リレーで利用可能なモデル", "中转站可用模型", "中轉站可用模型"],
  ["请先填写服务地址", "Gib zuerst die Dienstadresse ein", "Enter a service URL first", "Primero introduce la dirección del servicio", "Saisissez d’abord l’adresse du service", "Inserisci prima l’indirizzo del servizio", "Preencha primeiro o endereço do serviço", "먼저 서비스 주소를 입력하세요", "先にサービス URL を入力してください", "请先填写服务地址", "請先填寫服務位址"],
  ["点击选择或手动填写模型 ID", "Klicken oder eine Modell-ID eingeben", "Click to select or enter a model ID", "Haz clic para elegir o escribe un ID de modelo", "Cliquez pour sélectionner ou saisir un ID de modèle", "Fai clic per selezionare o inserire un ID modello", "Clique para selecionar ou introduzir um ID de modelo", "클릭하여 선택하거나 모델 ID를 입력하세요", "クリックして選択するかモデル ID を入力", "点击选择或手动填写模型 ID", "點選選擇或手動填寫模型 ID"],
  ["也可以手动填写模型 ID。", "Du kannst auch eine Modell-ID eingeben.", "You can also enter a model ID manually.", "También puedes escribir un ID de modelo.", "Vous pouvez aussi saisir un ID de modèle.", "Puoi anche inserire manualmente un ID modello.", "Também pode introduzir um ID de modelo.", "모델 ID를 직접 입력할 수도 있습니다.", "モデル ID を手動で入力することもできます。", "也可以手动填写模型 ID。", "也可以手動填寫模型 ID。"],
  ["没有匹配项，可直接保存手动填写的模型 ID。", "Keine Treffer. Du kannst die eingegebene Modell-ID speichern.", "No matches. You can save the manually entered model ID.", "No hay coincidencias. Puedes guardar el ID escrito.", "Aucun résultat. Vous pouvez enregistrer l’ID saisi.", "Nessuna corrispondenza. Puoi salvare l’ID inserito.", "Sem correspondências. Pode guardar o ID introduzido.", "일치하는 항목이 없습니다. 입력한 모델 ID를 저장할 수 있습니다.", "一致する項目がありません。入力したモデル ID を保存できます。", "没有匹配项，可直接保存手动填写的模型 ID。", "沒有相符項目，可直接儲存手動填寫的模型 ID。"],
  ["倍率 —", "Multiplikator —", "Multiplier —", "Multiplicador —", "Multiplicateur —", "Moltiplicatore —", "Multiplicador —", "배율 —", "倍率 —", "倍率 —", "倍率 —"],
  ["仅文本", "Nur Text", "Text only", "Solo texto", "Texte uniquement", "Solo testo", "Apenas texto", "텍스트만", "テキストのみ", "仅文本", "僅文字"],
  ["支持图片", "Bilder unterstützt", "Images supported", "Admite imágenes", "Images prises en charge", "Immagini supportate", "Imagens suportadas", "이미지 지원", "画像対応", "支持图片", "支援圖片"],
  ["上下文", "Kontext", "Context", "Contexto", "Contexte", "Contesto", "Contexto", "컨텍스트", "コンテキスト", "上下文", "內容"],
  ["用户名或电子邮件", "Benutzername oder E-Mail", "Username or email", "Nombre de usuario o correo electrónico", "Nom d’utilisateur ou e-mail", "Nome utente o e-mail", "Nome de utilizador ou e-mail", "사용자 이름 또는 이메일", "ユーザー名またはメールアドレス", "用户名或电子邮件", "使用者名稱或電子郵件"],
  ["用户名", "Benutzername", "Username", "Nombre de usuario", "Nom d’utilisateur", "Nome utente", "Nome de utilizador", "사용자 이름", "ユーザー名", "用户名", "使用者名稱"],
  ["密码", "Passwort", "Password", "Contraseña", "Mot de passe", "Password", "Palavra-passe", "비밀번호", "パスワード", "密码", "密碼"],
  ["请按下新组合键", "Drücke die neue Tastenkombination", "Press the new shortcut", "Pulsa el nuevo atajo", "Appuyez sur le nouveau raccourci", "Premi la nuova scorciatoia", "Prima o novo atalho", "새 단축키를 누르세요", "新しいショートカットを押してください", "请按下新组合键", "請按下新的快速鍵組合"],
  ["请输入用户名和密码", "Gib Benutzername und Passwort ein", "Enter your username and password", "Introduce tu nombre de usuario y contraseña", "Saisissez votre nom d’utilisateur et votre mot de passe", "Inserisci nome utente e password", "Introduza o nome de utilizador e a palavra-passe", "사용자 이름과 비밀번호를 입력하세요", "ユーザー名とパスワードを入力してください", "请输入用户名和密码", "請輸入使用者名稱和密碼"],
  ["未登录", "Nicht angemeldet", "Signed out", "No has iniciado sesión", "Non connecté", "Non autenticato", "Sem sessão iniciada", "로그아웃 상태", "未ログイン", "未登录", "未登入"],
  ["已附文字", "Text angehängt", "Text attached", "Texto adjunto", "Texte joint", "Testo allegato", "Texto anexado", "텍스트 첨부됨", "テキストを添付済み", "已附文字", "已附加文字"],
  ["未附文字", "Kein Text angehängt", "No text attached", "Sin texto adjunto", "Aucun texte joint", "Nessun testo allegato", "Sem texto anexado", "첨부된 텍스트 없음", "テキスト未添付", "未附文字", "未附加文字"],
  ["处理中…", "Wird verarbeitet…", "Processing…", "Procesando…", "Traitement…", "Elaborazione…", "A processar…", "처리 중…", "処理中…", "处理中…", "處理中…"],
  ["已取消登录", "Anmeldung abgebrochen", "Sign-in cancelled", "Inicio de sesión cancelado", "Connexion annulée", "Accesso annullato", "Início de sessão cancelado", "로그인이 취소됨", "ログインをキャンセルしました", "已取消登录", "已取消登入"],
  ["已退出登录", "Abgemeldet", "Signed out", "Sesión cerrada", "Déconnecté", "Disconnesso", "Sessão terminada", "로그아웃됨", "ログアウトしました", "已退出登录", "已登出"],
  ["已有帐号？登录", "Schon ein Konto? Anmelden", "Already have an account? Sign in", "¿Ya tienes una cuenta? Inicia sesión", "Vous avez déjà un compte ? Connectez-vous", "Hai già un account? Accedi", "Já tem uma conta? Entre", "계정이 있나요? 로그인", "アカウントをお持ちですか？ログイン", "已有帐号？登录", "已有帳號？登入"],
  ["还没有帐号？注册", "Noch kein Konto? Registrieren", "No account yet? Register", "¿Aún no tienes cuenta? Regístrate", "Pas encore de compte ? Inscrivez-vous", "Non hai ancora un account? Registrati", "Ainda não tem conta? Registe-se", "계정이 없나요? 가입", "アカウントをお持ちでないですか？登録", "还没有帐号？注册", "還沒有帳號？註冊"],
  ["至少 8 个字符", "Mindestens 8 Zeichen", "At least 8 characters", "Al menos 8 caracteres", "Au moins 8 caractères", "Almeno 8 caratteri", "Pelo menos 8 caracteres", "8자 이상", "8文字以上", "至少 8 个字符", "至少 8 個字元"],
  ["提问时附上当前显示器的整屏截图", "Beim Fragen einen Screenshot des aktuellen Monitors anhängen", "Attach a full-screen screenshot of the current monitor when asking", "Adjuntar una captura de pantalla completa del monitor actual al preguntar", "Joindre une capture du moniteur actuel lors de la question", "Allega uno screenshot dello schermo corrente quando fai una domanda", "Anexar uma captura do monitor atual ao perguntar", "질문할 때 현재 모니터 전체 화면 첨부", "質問時に現在のモニター全画面を添付", "提问时附上当前显示器的整屏截图", "提問時附加目前顯示器的整個螢幕截圖"],
  ["点击附上当前显示器的整屏截图", "Klicken, um den aktuellen Monitor anzuhängen", "Click to attach the current monitor", "Haz clic para adjuntar el monitor actual", "Cliquez pour joindre le moniteur actuel", "Fai clic per allegare il monitor corrente", "Clique para anexar o monitor atual", "현재 모니터 전체 화면을 첨부하려면 클릭", "クリックして現在のモニター全画面を添付", "点击附上当前显示器的整屏截图", "點選附加目前顯示器的整個螢幕截圖"],
  ["点击取消附加整屏截图", "Klicken, um den Vollbild-Screenshot zu entfernen", "Click to remove the full-screen screenshot", "Haz clic para quitar la captura completa", "Cliquez pour retirer la capture plein écran", "Fai clic per rimuovere lo screenshot intero", "Clique para remover a captura de ecrã inteira", "전체 화면 스크린샷을 제거하려면 클릭", "クリックして全画面スクリーンショットを解除", "点击取消附加整屏截图", "點選取消附加整個螢幕截圖"],
  ["整屏截图预览", "Vollbild-Screenshot-Vorschau", "Full-screen screenshot preview", "Vista previa de la captura completa", "Aperçu de la capture plein écran", "Anteprima screenshot intero", "Pré-visualização da captura de ecrã inteira", "전체 화면 스크린샷 미리 보기", "全画面スクリーンショットのプレビュー", "整屏截图预览", "整個螢幕截圖預覽"],
  ["选区截图预览", "Auswahl-Screenshot-Vorschau", "Selection screenshot preview", "Vista previa de la captura de selección", "Aperçu de la capture de sélection", "Anteprima screenshot selezione", "Pré-visualização da captura da seleção", "선택 영역 스크린샷 미리 보기", "選択範囲スクリーンショットのプレビュー", "选区截图预览", "選取區域截圖預覽"],
  ["预览图片", "Bildvorschau", "Preview image", "Vista previa de imagen", "Aperçu de l’image", "Anteprima immagine", "Pré-visualizar imagem", "이미지 미리 보기", "画像をプレビュー", "预览图片", "預覽圖片"],
  ["点击放大或还原", "Klicken zum Vergrößern oder Zurücksetzen", "Click to enlarge or restore", "Haz clic para ampliar o restaurar", "Cliquez pour agrandir ou rétablir", "Fai clic per ingrandire o ripristinare", "Clique para ampliar ou restaurar", "클릭하여 확대 또는 복원", "クリックして拡大または元に戻す", "点击放大或还原", "點選放大或還原"],
  ["与官网账户一致", "Dasselbe Konto wie auf der Website", "Same account as the website", "La misma cuenta que en el sitio web", "Même compte que sur le site", "Stesso account del sito", "A mesma conta do site", "웹사이트와 같은 계정", "公式サイトと同じアカウント", "与官网账户一致", "與官方網站帳戶一致"],
  ["仅发送至上方地址", "Nur an die obige Adresse senden", "Send only to the address above", "Enviar solo a la dirección anterior", "Envoyer uniquement à l’adresse ci-dessus", "Invia solo all’indirizzo sopra", "Enviar apenas para o endereço acima", "위 주소로만 전송", "上のアドレスにのみ送信", "仅发送至上方地址", "僅傳送至上方位址"],
  ["仅发送选区图片", "Nur das Auswahlbild senden", "Send selection image only", "Enviar solo la imagen seleccionada", "Envoyer uniquement l’image sélectionnée", "Invia solo l’immagine selezionata", "Enviar apenas a imagem da seleção", "선택 영역 이미지만 전송", "選択範囲の画像のみ送信", "仅发送选区图片", "僅傳送選取區域圖片"],
  ["停止", "Stopp", "Stop", "Detener", "Arrêter", "Ferma", "Parar", "중지", "停止", "停止", "停止"],
  ["关闭 · Esc", "Schließen · Esc", "Close · Esc", "Cerrar · Esc", "Fermer · Esc", "Chiudi · Esc", "Fechar · Esc", "닫기 · Esc", "閉じる · Esc", "关闭 · Esc", "關閉 · Esc"],
  ["发送时附上以下内容", "Beim Senden Folgendes anhängen", "Attach the following when sending", "Adjuntar lo siguiente al enviar", "Joindre les éléments suivants lors de l’envoi", "Allega quanto segue durante l’invio", "Anexar o seguinte ao enviar", "보낼 때 다음 항목 첨부", "送信時に次を添付", "发送时附上以下内容", "傳送時附加以下內容"],
  ["发送时附上以下文字", "Beim Senden folgenden Text anhängen", "Attach the following text when sending", "Adjuntar el siguiente texto al enviar", "Joindre le texte suivant lors de l’envoi", "Allega il testo seguente durante l’invio", "Anexar o texto seguinte ao enviar", "보낼 때 다음 텍스트 첨부", "送信時に次のテキストを添付", "发送时附上以下文字", "傳送時附加以下文字"],
  ["启动后只显示托盘图标。", "Nach dem Start wird nur das Taskleistensymbol angezeigt.", "After startup, only the tray icon is shown.", "Tras iniciar, solo se muestra el icono de la bandeja.", "Après le démarrage, seule l’icône de la zone de notification s’affiche.", "All’avvio viene mostrata solo l’icona nell’area di notifica.", "Após o arranque, apenas o ícone da área de notificação é apresentado.", "시작 후 트레이 아이콘만 표시됩니다.", "起動後はトレイアイコンだけが表示されます。", "启动后只显示托盘图标。", "啟動後只顯示系統匣圖示。"],
  ["将附上当前显示器的整屏截图", "Der gesamte aktuelle Monitor wird angehängt", "Attach a full-screen screenshot of the current monitor", "Se adjuntará una captura completa del monitor actual", "Une capture plein écran du moniteur actuel sera jointe", "Verrà allegato uno screenshot dello schermo corrente", "Será anexada uma captura do monitor atual", "현재 모니터 전체 화면 스크린샷 첨부", "現在のモニター全画面を添付", "将附上当前显示器的整屏截图", "會附加目前顯示器的整個螢幕截圖"],
  ["尝试读取附近文字、控件信息或本地 Codex 对话。开启后，框选时还会默认附上当前显示器的整屏截图。", "Versucht, nahegelegenen Text, Steuerelemente oder lokale Codex-Unterhaltungen zu lesen. Bei Aktivierung wird bei einer Auswahl standardmäßig auch der aktuelle Monitor angehängt.", "Try to read nearby text, controls, or local Codex conversations. When enabled, the current monitor is also attached by default during selection.", "Intenta leer texto cercano, controles o conversaciones locales de Codex. Al activarlo, también se adjunta por defecto el monitor actual al seleccionar.", "Tente de lire le texte, les contrôles ou les conversations Codex locales proches. Une fois activé, le moniteur actuel est aussi joint par défaut lors d’une sélection.", "Tenta di leggere testo vicino, controlli o conversazioni Codex locali. Quando attivo, durante la selezione viene allegato anche lo schermo corrente.", "Tenta ler texto, controlos ou conversas locais do Codex. Quando ativado, o monitor atual também é anexado por predefinição ao selecionar.", "주변 텍스트, 컨트롤 또는 로컬 Codex 대화를 읽습니다. 켜면 선택할 때 현재 모니터도 기본으로 첨부됩니다.", "近くのテキスト、コントロール、ローカル Codex 会話の読み取りを試みます。有効にすると、選択時に現在のモニターも標準で添付されます。", "尝试读取附近文字、控件信息或本地 Codex 对话。开启后，框选时还会默认附上当前显示器的整屏截图。", "嘗試讀取附近文字、控制項資訊或本機 Codex 對話。開啟後，框選時也會預設附加目前顯示器的整個螢幕截圖。"],
  ["请从列表中选择可用模型", "Wähle ein verfügbares Modell aus der Liste", "Select an available model from the list", "Selecciona un modelo disponible de la lista", "Sélectionnez un modèle disponible dans la liste", "Seleziona un modello disponibile dall’elenco", "Selecione um modelo disponível na lista", "목록에서 사용 가능한 모델을 선택하세요", "一覧から利用可能なモデルを選択してください", "请从列表中选择可用模型", "請從清單中選擇可用模型"],
  ["，也可以手动填写模型 ID。", ", du kannst auch eine Modell-ID eingeben.", ", or enter a model ID manually.", ", o escribe un ID de modelo.", ", ou saisissez un ID de modèle.", ", oppure inserisci manualmente un ID modello.", ", ou introduza manualmente um ID de modelo.", ", 또는 모델 ID를 직접 입력하세요.", "、モデル ID を手動入力することもできます。", "，也可以手动填写模型 ID。", "，也可以手動填寫模型 ID。"],
];

const dictionary: Record<string, Record<LanguageCode, string>> = Object.fromEntries(
  rows.map(([key, ...values]) => [
    key,
    Object.fromEntries(LANGUAGES.map(({ code }, index) => [code, values[index] || key])),
  ]),
) as Record<string, Record<LanguageCode, string>>;
const reverseDictionary: Record<string, string> = {};
for (const [key, values] of Object.entries(dictionary)) {
  for (const value of Object.values(values)) reverseDictionary[value] ||= key;
}

export function normalizeLanguage(value?: string): LanguageCode {
  return LANGUAGES.some(({ code }) => code === value) ? (value as LanguageCode) : "zh-CN";
}

export function translate(value: string, language: string): string {
  const code = normalizeLanguage(language);
  return dictionary[value]?.[code] || value;
}

const originals = new WeakMap<Text, string>();
const attributeNames = ["placeholder", "title", "aria-label"] as const;

export function localizeDom(root: ParentNode, language: string) {
  const code = normalizeLanguage(language);
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const nodes: Text[] = [];
  let node: Node | null;
  while ((node = walker.nextNode())) nodes.push(node as Text);
  for (const text of nodes) {
    if (!text.parentElement || /^(SCRIPT|STYLE|OPTION)$/.test(text.parentElement.tagName)) continue;
    const raw = originals.get(text) ?? text.nodeValue ?? "";
    const leading = raw.match(/^\s*/)?.[0] || "";
    const trailing = raw.match(/\s*$/)?.[0] || "";
    const value = raw.trim();
    const source = dictionary[value] ? value : reverseDictionary[value] || value;
    originals.set(text, source);
    if (source && dictionary[source]) {
      const next = leading + dictionary[source][code] + trailing;
      if (text.nodeValue !== next) text.nodeValue = next;
    }
  }
  if (root instanceof Element || root instanceof Document) {
    root.querySelectorAll<HTMLElement>("*").forEach((element) => {
      for (const name of attributeNames) {
        const raw = element.dataset[`qa${name}`] || element.getAttribute(name);
        if (!raw) continue;
        const source = dictionary[raw] ? raw : reverseDictionary[raw] || raw;
        if (!dictionary[source]) continue;
        element.dataset[`qa${name}`] = source;
        const next = dictionary[source][code];
        if (element.getAttribute(name) !== next) element.setAttribute(name, next);
      }
    });
  }
}

export function observeLocale(root: HTMLElement, language: string) {
  localizeDom(root, language);
  const observer = new MutationObserver(() => {
    localizeDom(root, language);
  });
  observer.observe(root, { childList: true, subtree: true, characterData: true });
  return () => observer.disconnect();
}
